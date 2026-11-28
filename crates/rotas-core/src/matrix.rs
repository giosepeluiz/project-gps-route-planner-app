//! Matriz de tempos com reserva: TomTom (com trânsito) → OpenRouteService
//! (sem trânsito) → estimativa por distância.
//! Port de `src/lib/server/matrix.ts` do site.
//!
//! Cota: o plano gratuito da TomTom tem poucas requisições de matriz por mês.
//! Por isso o cache é POR PAR de locais (origem → destino): ao adicionar uma
//! parada, só os pares novos são consultados.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cache::{Cache, CacheExt};
use crate::coords::LatLng;
use crate::geo::{estimate_seconds, haversine_meters};
use crate::resilience::{with_policy, Attempt, CallError, CircuitBreaker, Policy};
use crate::solver::time_slot;
use crate::timefmt::{iso_utc, utc_weekday};

/// Não existe caminho de carro entre dois locais (ex.: separados pelo mar).
/// Balsas não contam; pontes e túneis (inclusive trens de carros, como o
/// Eurotúnel), sim.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoRoute {
    pub from: Option<LatLng>,
    pub to: Option<LatLng>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CellBlock {
    /// `seconds[i][j]` = tempo de `origins[i]` até `destinations[j]`.
    pub seconds: Vec<Vec<f64>>,
    pub meters: Option<Vec<Vec<f64>>>,
}

#[async_trait]
pub trait MatrixProvider: Send + Sync {
    fn name(&self) -> &str;
    fn traffic_aware(&self) -> bool;
    /// Texto mostrado na interface como fonte dos dados.
    fn label(&self) -> &str;
    /// Sem rede e sem custo: não passa por cache, tempo limite nem circuit breaker.
    fn is_local(&self) -> bool {
        false
    }
    async fn get_cells(
        &self,
        origins: &[LatLng],
        destinations: &[LatLng],
        depart_at_ms: i64,
    ) -> Result<CellBlock, Attempt<NoRoute>>;
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MatrixResult {
    pub seconds: Vec<Vec<f64>>,
    pub meters: Option<Vec<Vec<f64>>>,
    /// Nome do provedor que respondeu.
    pub source: String,
    pub label: String,
    pub traffic_aware: bool,
    /// `true` quando é a estimativa por distância (último recurso).
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MatrixError {
    NoRoute(NoRoute),
    Failed(String),
}

impl std::fmt::Display for MatrixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoute(_) => write!(f, "Não existe caminho de carro entre os locais."),
            Self::Failed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for MatrixError {}

/// Trânsito ao vivo só faz sentido para saídas na próxima hora.
const LIVE_WINDOW_MS: i64 = 60 * 60 * 1000;

pub fn is_near_now(depart_at_ms: i64, now_ms: i64) -> bool {
    depart_at_ms - now_ms < LIVE_WINDOW_MS
}

fn point_key(p: LatLng) -> String {
    format!("{:.4},{:.4}", p.lat, p.lng)
}

fn empty_block(rows: usize, cols: usize) -> Vec<Vec<f64>> {
    vec![vec![f64::NAN; cols]; rows]
}

fn assert_complete(block: &[Vec<f64>], provider: &str) -> Result<(), Attempt<NoRoute>> {
    if block.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Attempt::Failed(format!(
            "{provider}: matriz incompleta (algum trecho sem rota)."
        )));
    }
    Ok(())
}

fn system_now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

// ---------- TomTom ----------

/// Corpo do pedido da TomTom Matrix Routing v2.
///
/// A Matrix v2 só aceita `avoid` "tollRoads" e "unpavedRoads" (com "ferries"
/// responde 400). A trava contra balsas fica no traçado de cada trecho.
pub fn tomtom_body(
    origins: &[LatLng],
    destinations: &[LatLng],
    depart_at_ms: i64,
    now_ms: i64,
    traffic: &str,
    depart_override_ms: Option<i64>,
) -> Value {
    let point = |p: &LatLng| json!({ "point": { "latitude": p.lat, "longitude": p.lng } });
    // `departAt` precisa estar no futuro; para saídas imediatas vale "now".
    let depart = match depart_override_ms {
        Some(ms) => iso_utc(ms),
        None if depart_at_ms - now_ms < 60_000 => "now".to_owned(),
        None => iso_utc(depart_at_ms),
    };
    json!({
        "origins": origins.iter().map(point).collect::<Vec<_>>(),
        "destinations": destinations.iter().map(point).collect::<Vec<_>>(),
        "options": { "departAt": depart, "traffic": traffic, "routeType": "fastest", "travelMode": "car" },
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TomTomResponse {
    data: Option<Vec<TomTomCell>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TomTomCell {
    origin_index: usize,
    destination_index: usize,
    route_summary: Option<TomTomSummary>,
    detailed_error: Option<TomTomDetailedError>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TomTomSummary {
    travel_time_in_seconds: Option<f64>,
    length_in_meters: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TomTomDetailedError {
    inner_error: Option<TomTomInnerError>,
}

#[derive(Debug, Deserialize)]
struct TomTomInnerError {
    code: Option<String>,
}

impl TomTomCell {
    fn is_no_route(&self) -> bool {
        self.detailed_error
            .as_ref()
            .and_then(|e| e.inner_error.as_ref())
            .and_then(|i| i.code.as_deref())
            == Some("NO_ROUTE_FOUND")
    }
}

/// Tempo e metros por célula, na forma da matriz pedida.
pub type TomTomCells = (Vec<Vec<f64>>, Vec<Vec<f64>>);

/// Resposta da TomTom → `(tempo, metros)` por célula, na forma da matriz
/// pedida. `Err` quando alguma célula não tem caminho.
pub fn parse_tomtom(
    response: &str,
    origins: &[LatLng],
    destinations: &[LatLng],
) -> Result<TomTomCells, TomTomParseError> {
    let parsed: TomTomResponse =
        serde_json::from_str(response).map_err(|e| TomTomParseError::Invalid(e.to_string()))?;
    let cells = parsed.data.unwrap_or_default();
    if let Some(cell) = cells.iter().find(|c| c.is_no_route()) {
        return Err(TomTomParseError::NoRoute(NoRoute {
            from: origins.get(cell.origin_index).copied(),
            to: destinations.get(cell.destination_index).copied(),
        }));
    }
    let mut seconds = empty_block(origins.len(), destinations.len());
    let mut meters = empty_block(origins.len(), destinations.len());
    for cell in &cells {
        let Some(summary) = &cell.route_summary else {
            continue;
        };
        let Some(time) = summary.travel_time_in_seconds else {
            continue;
        };
        if cell.origin_index < origins.len() && cell.destination_index < destinations.len() {
            seconds[cell.origin_index][cell.destination_index] = time;
            meters[cell.origin_index][cell.destination_index] = summary.length_in_meters.unwrap_or(f64::NAN);
        }
    }
    Ok((seconds, meters))
}

#[derive(Debug, PartialEq)]
pub enum TomTomParseError {
    NoRoute(NoRoute),
    Invalid(String),
}

/// Resposta crua da TomTom diz que alguma célula não tem caminho?
fn tomtom_says_no_route(response: &str) -> bool {
    serde_json::from_str::<TomTomResponse>(response)
        .ok()
        .and_then(|r| r.data)
        .is_some_and(|cells| cells.iter().any(TomTomCell::is_no_route))
}

/// Mensagem de erro de rede sem a URL (que leva a chave da API).
fn net_error(e: reqwest::Error) -> String {
    e.without_url().to_string()
}

async fn post_text(
    client: &reqwest::Client,
    url: &str,
    body: &Value,
    auth_header: Option<&str>,
) -> Result<String, Attempt<NoRoute>> {
    let mut request = client.post(url).json(body);
    if let Some(key) = auth_header {
        request = request.header("Authorization", key);
    }
    let response = request.send().await.map_err(|e| Attempt::Failed(net_error(e)))?;
    if !response.status().is_success() {
        return Err(Attempt::Failed(format!("HTTP {}", response.status().as_u16())));
    }
    response.text().await.map_err(|e| Attempt::Failed(net_error(e)))
}

/// TomTom Matrix Routing v2, síncrono. O limite síncrono é de 100 células por
/// requisição no plano comum, então a matriz é pedida em blocos.
pub struct TomTomMatrix {
    api_key: String,
    client: reqwest::Client,
    max_cells: usize,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl TomTomMatrix {
    pub fn new(api_key: impl Into<String>, client: reqwest::Client) -> Self {
        Self {
            api_key: api_key.into(),
            client,
            max_cells: 100,
            now: Box::new(system_now_ms),
        }
    }

    fn url(&self) -> String {
        format!("https://api.tomtom.com/routing/matrix/2?key={}", self.api_key)
    }
}

#[async_trait]
impl MatrixProvider for TomTomMatrix {
    fn name(&self) -> &str {
        "tomtom"
    }
    fn traffic_aware(&self) -> bool {
        true
    }
    fn label(&self) -> &str {
        "TomTom com trânsito"
    }

    async fn get_cells(
        &self,
        origins: &[LatLng],
        destinations: &[LatLng],
        depart_at_ms: i64,
    ) -> Result<CellBlock, Attempt<NoRoute>> {
        let now = (self.now)();
        let live = is_near_now(depart_at_ms, now);
        let traffic = if live { "live" } else { "historical" };
        let mut seconds = empty_block(origins.len(), destinations.len());
        let mut meters = empty_block(origins.len(), destinations.len());
        let rows_per_request = (self.max_cells / destinations.len().max(1)).max(1);
        let url = self.url();

        for (chunk_index, chunk) in origins.chunks(rows_per_request).enumerate() {
            let from = chunk_index * rows_per_request;
            let body = tomtom_body(chunk, destinations, depart_at_ms, now, traffic, None);
            let mut text = post_text(&self.client, &url, &body, None).await?;
            // Com trânsito ao vivo, uma interdição momentânea (evento, obra) faz a
            // TomTom dizer NO_ROUTE_FOUND até de um ponto para ele mesmo. Antes de
            // concluir que não há caminho de carro, confere com o trânsito histórico
            // do mesmo horário.
            if live && tomtom_says_no_route(&text) {
                let later = depart_at_ms.max(now + 60_000);
                let body = tomtom_body(chunk, destinations, depart_at_ms, now, "historical", Some(later));
                text = post_text(&self.client, &url, &body, None).await?;
            }
            match parse_tomtom(&text, chunk, destinations) {
                Ok((s, m)) => {
                    for (i, (srow, mrow)) in s.into_iter().zip(m).enumerate() {
                        seconds[from + i] = srow;
                        meters[from + i] = mrow;
                    }
                }
                Err(TomTomParseError::NoRoute(n)) => return Err(Attempt::Definitive(n)),
                Err(TomTomParseError::Invalid(e)) => return Err(Attempt::Failed(format!("tomtom: {e}"))),
            }
        }
        assert_complete(&seconds, "tomtom")?;
        Ok(CellBlock {
            seconds,
            meters: Some(meters),
        })
    }
}

// ---------- OpenRouteService ----------

#[derive(Debug, Deserialize)]
struct OrsResponse {
    durations: Option<Vec<Vec<Option<f64>>>>,
    distances: Option<Vec<Vec<Option<f64>>>>,
}

/// Corpo do pedido do OpenRouteService (coordenadas em `[lon, lat]`).
pub fn ors_body(origins: &[LatLng], destinations: &[LatLng]) -> Value {
    let locations: Vec<Value> = origins
        .iter()
        .chain(destinations)
        .map(|p| json!([p.lng, p.lat]))
        .collect();
    json!({
        "locations": locations,
        "sources": (0..origins.len()).collect::<Vec<_>>(),
        "destinations": (0..destinations.len()).map(|i| origins.len() + i).collect::<Vec<_>>(),
        "metrics": ["duration", "distance"],
    })
}

/// Resposta do OpenRouteService → matriz. Célula nula = sem caminho.
pub fn parse_ors(
    response: &str,
    origins: &[LatLng],
    destinations: &[LatLng],
) -> Result<CellBlock, Attempt<NoRoute>> {
    let parsed: OrsResponse =
        serde_json::from_str(response).map_err(|e| Attempt::Failed(format!("openrouteservice: {e}")))?;
    let durations = parsed.durations.as_ref();
    let mut seconds = empty_block(origins.len(), destinations.len());
    for (i, from) in origins.iter().enumerate() {
        for (j, to) in destinations.iter().enumerate() {
            match durations.and_then(|d| d.get(i)).and_then(|row| row.get(j)) {
                Some(Some(v)) => seconds[i][j] = v.round(),
                Some(None) => {
                    return Err(Attempt::Definitive(NoRoute {
                        from: Some(*from),
                        to: Some(*to),
                    }));
                }
                None => {}
            }
        }
    }
    assert_complete(&seconds, "openrouteservice")?;
    let meters = parsed.distances.map(|d| {
        (0..origins.len())
            .map(|i| {
                (0..destinations.len())
                    .map(|j| {
                        d.get(i)
                            .and_then(|r| r.get(j))
                            .copied()
                            .flatten()
                            .unwrap_or(f64::NAN)
                    })
                    .collect()
            })
            .collect()
    });
    Ok(CellBlock { seconds, meters })
}

/// OpenRouteService (reserva, SEM trânsito), com a chave no cabeçalho `Authorization`.
pub struct OrsMatrix {
    api_key: String,
    client: reqwest::Client,
}

impl OrsMatrix {
    pub fn new(api_key: impl Into<String>, client: reqwest::Client) -> Self {
        Self {
            api_key: api_key.into(),
            client,
        }
    }
}

#[async_trait]
impl MatrixProvider for OrsMatrix {
    fn name(&self) -> &str {
        "openrouteservice"
    }
    fn traffic_aware(&self) -> bool {
        false
    }
    fn label(&self) -> &str {
        "OpenRouteService, sem previsão de trânsito"
    }

    async fn get_cells(
        &self,
        origins: &[LatLng],
        destinations: &[LatLng],
        _depart_at_ms: i64,
    ) -> Result<CellBlock, Attempt<NoRoute>> {
        let body = ors_body(origins, destinations);
        let text = post_text(
            &self.client,
            "https://api.openrouteservice.org/v2/matrix/driving-car",
            &body,
            Some(&self.api_key),
        )
        .await?;
        parse_ors(&text, origins, destinations)
    }
}

// ---------- Estimativa ----------

/// Último recurso: haversine × 1.4 ÷ 35 km/h. Sempre rotulado como estimativa.
pub struct EstimateProvider;

#[async_trait]
impl MatrixProvider for EstimateProvider {
    fn name(&self) -> &str {
        "estimativa"
    }
    fn traffic_aware(&self) -> bool {
        false
    }
    fn label(&self) -> &str {
        "Estimativa por distância, sem previsão de trânsito"
    }
    fn is_local(&self) -> bool {
        true
    }
    async fn get_cells(
        &self,
        origins: &[LatLng],
        destinations: &[LatLng],
        _depart_at_ms: i64,
    ) -> Result<CellBlock, Attempt<NoRoute>> {
        let seconds = origins
            .iter()
            .map(|a| destinations.iter().map(|b| estimate_seconds(*a, *b)).collect())
            .collect();
        let meters = origins
            .iter()
            .map(|a| {
                destinations
                    .iter()
                    .map(|b| (haversine_meters(*a, *b) * 1.4).round())
                    .collect()
            })
            .collect();
        Ok(CellBlock {
            seconds,
            meters: Some(meters),
        })
    }
}

// ---------- Serviço ----------

/// Divide os pares que faltam em até dois pedidos retangulares, para não pedir
/// a matriz inteira quando só entrou um local novo:
/// 1) as origens com muitos destinos faltando × esses destinos;
/// 2) o que sobrar: origens restantes × destinos restantes.
pub fn plan_requests(missing: &[(usize, usize)]) -> Vec<(Vec<usize>, Vec<usize>)> {
    if missing.is_empty() {
        return Vec::new();
    }
    let mut by_origin: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let mut all_destinations = BTreeSet::new();
    for &(i, j) in missing {
        by_origin.entry(i).or_default().insert(j);
        all_destinations.insert(j);
    }
    let half = all_destinations.len() as f64 / 2.0;
    let (heavy, light): (Vec<_>, Vec<_>) = by_origin
        .into_iter()
        .partition(|(_, dests)| dests.len() as f64 > half);

    [heavy, light]
        .into_iter()
        .filter(|group| !group.is_empty())
        .map(|group| {
            let destinations: BTreeSet<usize> = group.iter().flat_map(|(_, d)| d.iter().copied()).collect();
            (
                group.into_iter().map(|(o, _)| o).collect(),
                destinations.into_iter().collect(),
            )
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct CachedCell {
    s: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    m: Option<f64>,
}

const HISTORICAL_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
const LIVE_TTL: Duration = Duration::from_secs(15 * 60);

pub struct MatrixService {
    providers: Vec<Arc<dyn MatrixProvider>>,
    cache: Arc<dyn Cache>,
    policy: Policy,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
    breakers: HashMap<String, CircuitBreaker>,
}

impl MatrixService {
    /// `providers` em ordem de preferência. A estimativa entra sozinha no fim.
    pub fn new(providers: Vec<Arc<dyn MatrixProvider>>, cache: Arc<dyn Cache>) -> Self {
        let mut chain: Vec<Arc<dyn MatrixProvider>> =
            providers.into_iter().filter(|p| !p.is_local()).collect();
        chain.push(Arc::new(EstimateProvider));
        let breakers = chain
            .iter()
            .map(|p| (p.name().to_owned(), CircuitBreaker::new(p.name())))
            .collect();
        Self {
            providers: chain,
            cache,
            policy: Policy::default(),
            now: Box::new(system_now_ms),
            breakers,
        }
    }

    pub fn with_policy(mut self, policy: Policy) -> Self {
        self.policy = policy;
        self
    }

    pub fn with_clock(mut self, now: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.now = Box::new(now);
        self
    }

    pub async fn get_matrix(
        &self,
        points: &[LatLng],
        depart_at_ms: i64,
    ) -> Result<MatrixResult, MatrixError> {
        let mut last_error = String::from("nenhum provedor respondeu");
        for provider in &self.providers {
            match self.fetch_matrix(provider.as_ref(), points, depart_at_ms).await {
                Ok((seconds, meters)) => {
                    return Ok(MatrixResult {
                        seconds,
                        meters,
                        source: provider.name().to_owned(),
                        label: provider.label().to_owned(),
                        traffic_aware: provider.traffic_aware(),
                        estimated: provider.is_local(),
                    });
                }
                // "Sem caminho" é resposta, não falha: não cai na estimativa em linha reta.
                Err(CallError::Definitive(no_route)) => return Err(MatrixError::NoRoute(no_route)),
                Err(other) => last_error = other.message(),
            }
        }
        Err(MatrixError::Failed(last_error))
    }

    async fn fetch_matrix(
        &self,
        provider: &dyn MatrixProvider,
        points: &[LatLng],
        depart_at_ms: i64,
    ) -> Result<(Vec<Vec<f64>>, Option<Vec<Vec<f64>>>), CallError<NoRoute>> {
        let n = points.len();
        let mut seconds = empty_block(n, n);
        let mut meters = empty_block(n, n);
        for i in 0..n {
            seconds[i][i] = 0.0;
            meters[i][i] = 0.0;
        }

        if provider.is_local() {
            let block = provider
                .get_cells(points, points, depart_at_ms)
                .await
                .map_err(|a| match a {
                    Attempt::Definitive(d) => CallError::Definitive(d),
                    Attempt::Failed(m) => CallError::Failed(m),
                })?;
            return Ok((block.seconds, block.meters));
        }

        // Chave: coordenadas (4 casas) + dia da semana + faixa de 15 min + provedor.
        // Com trânsito ao vivo, a faixa é a do instante real e o cache dura 15 min.
        let now = (self.now)();
        let live = provider.traffic_aware() && is_near_now(depart_at_ms, now);
        let slot = if !provider.traffic_aware() {
            "-".to_owned()
        } else if live {
            format!("live:{}", time_slot(depart_at_ms))
        } else {
            format!(
                "{}:{}",
                utc_weekday(depart_at_ms),
                time_slot(depart_at_ms).rem_euclid(96)
            )
        };
        let ttl = if live { LIVE_TTL } else { HISTORICAL_TTL };
        // Uma entrada de cache por ORIGEM (com todos os destinos já conhecidos).
        let row_key = |i: usize| format!("mx:v1:{}:{slot}:{}", provider.name(), point_key(points[i]));
        let mut rows: Vec<HashMap<String, CachedCell>> = (0..n)
            .map(|i| self.cache.get(&row_key(i)).unwrap_or_default())
            .collect();

        let mut missing = Vec::new();
        for i in 0..n {
            for j in 0..n {
                if i == j {
                    continue;
                }
                match rows[i].get(&point_key(points[j])) {
                    Some(hit) => {
                        seconds[i][j] = hit.s;
                        meters[i][j] = hit.m.unwrap_or(f64::NAN);
                    }
                    None => missing.push((i, j)),
                }
            }
        }

        let breaker = &self.breakers[provider.name()];
        let mut changed = BTreeSet::new();
        for (origin_idx, dest_idx) in plan_requests(&missing) {
            let origins: Vec<LatLng> = origin_idx.iter().map(|&i| points[i]).collect();
            let destinations: Vec<LatLng> = dest_idx.iter().map(|&j| points[j]).collect();
            let block = with_policy(breaker, self.policy, || {
                provider.get_cells(&origins, &destinations, depart_at_ms)
            })
            .await?;
            for (a, &i) in origin_idx.iter().enumerate() {
                for (b, &j) in dest_idx.iter().enumerate() {
                    if i == j {
                        continue;
                    }
                    let Some(&s) = block
                        .seconds
                        .get(a)
                        .and_then(|r| r.get(b))
                        .filter(|v| v.is_finite())
                    else {
                        continue;
                    };
                    let m = block
                        .meters
                        .as_ref()
                        .and_then(|mm| mm.get(a))
                        .and_then(|r| r.get(b))
                        .copied();
                    let m = m.filter(|v| v.is_finite());
                    seconds[i][j] = s;
                    meters[i][j] = m.unwrap_or(f64::NAN);
                    rows[i].insert(point_key(points[j]), CachedCell { s, m });
                    changed.insert(i);
                }
            }
        }
        for i in changed {
            self.cache.set(&row_key(i), &rows[i], ttl);
        }

        assert_complete(&seconds, provider.name()).map_err(|a| match a {
            Attempt::Definitive(d) => CallError::Definitive(d),
            Attempt::Failed(m) => CallError::Failed(m),
        })?;
        let has_meters = meters.iter().flatten().all(|v| v.is_finite());
        Ok((seconds, has_meters.then_some(meters)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryCache;
    use std::sync::Mutex;

    fn pt(lat: f64, lng: f64) -> LatLng {
        LatLng::new(lat, lng)
    }

    // ---- plan_requests ----

    #[test]
    fn plan_requests_vazio_e_um_local_novo() {
        assert!(plan_requests(&[]).is_empty());
        // Entrou o local 3: faltam (3, 0..2) e (0..2, 3).
        let missing = [(0, 3), (1, 3), (2, 3), (3, 0), (3, 1), (3, 2)];
        let reqs = plan_requests(&missing);
        // Nenhum pedido pode ser a matriz toda, e todos os pares precisam estar cobertos.
        for &(i, j) in &missing {
            assert!(
                reqs.iter().any(|(o, d)| o.contains(&i) && d.contains(&j)),
                "({i},{j})"
            );
        }
        let cells: usize = reqs.iter().map(|(o, d)| o.len() * d.len()).sum();
        assert!(cells <= 16, "{cells}");
    }

    // ---- provedor falso ----

    struct Mock {
        name: &'static str,
        traffic: bool,
        mode: Mode,
        requests: Mutex<Vec<(usize, usize)>>,
    }

    #[derive(Clone)]
    enum Mode {
        Ok,
        Fail,
        NoRoute,
    }

    impl Mock {
        fn new(name: &'static str, mode: Mode) -> Arc<Self> {
            Arc::new(Self {
                name,
                traffic: true,
                mode,
                requests: Mutex::new(Vec::new()),
            })
        }
        fn calls(&self) -> Vec<(usize, usize)> {
            self.requests.lock().unwrap().clone()
        }
    }

    #[async_trait]
    impl MatrixProvider for Mock {
        fn name(&self) -> &str {
            self.name
        }
        fn traffic_aware(&self) -> bool {
            self.traffic
        }
        fn label(&self) -> &str {
            "mock"
        }
        async fn get_cells(
            &self,
            o: &[LatLng],
            d: &[LatLng],
            _at: i64,
        ) -> Result<CellBlock, Attempt<NoRoute>> {
            self.requests.lock().unwrap().push((o.len(), d.len()));
            match self.mode {
                Mode::Fail => Err(Attempt::Failed("rede".into())),
                Mode::NoRoute => Err(Attempt::Definitive(NoRoute {
                    from: Some(o[0]),
                    to: Some(d[0]),
                })),
                Mode::Ok => Ok(CellBlock {
                    seconds: o
                        .iter()
                        .map(|a| {
                            d.iter()
                                .map(|b| ((a.lat - b.lat).abs() * 1000.0).round())
                                .collect()
                        })
                        .collect(),
                    meters: Some(
                        o.iter()
                            .map(|a| {
                                d.iter()
                                    .map(|b| ((a.lat - b.lat).abs() * 5000.0).round())
                                    .collect()
                            })
                            .collect(),
                    ),
                }),
            }
        }
    }

    fn service(providers: Vec<Arc<dyn MatrixProvider>>) -> MatrixService {
        MatrixService::new(providers, Arc::new(MemoryCache::new(100)))
            .with_policy(Policy {
                timeout: Duration::from_secs(1),
                retries: 0,
            })
            .with_clock(|| 0)
    }

    const FAR_FUTURE: i64 = 30 * 24 * 3600 * 1000;

    #[tokio::test]
    async fn usa_o_primeiro_provedor_e_poe_zero_na_diagonal() {
        let mock = Mock::new("a", Mode::Ok);
        let svc = service(vec![mock.clone()]);
        let pts = [pt(1.0, 0.0), pt(2.0, 0.0), pt(4.0, 0.0)];
        let r = svc.get_matrix(&pts, FAR_FUTURE).await.unwrap();
        assert_eq!(r.source, "a");
        assert!(!r.estimated);
        assert_eq!(r.seconds[0][1], 1000.0);
        assert_eq!(r.seconds[2][0], 3000.0);
        assert_eq!(r.seconds[1][1], 0.0);
        assert_eq!(r.meters.unwrap()[0][2], 15_000.0);
    }

    #[tokio::test]
    async fn cache_por_par_so_pede_o_que_falta() {
        let mock = Mock::new("a", Mode::Ok);
        let svc = service(vec![mock.clone()]);
        let mut pts = vec![pt(1.0, 0.0), pt(2.0, 0.0), pt(3.0, 0.0)];
        svc.get_matrix(&pts, FAR_FUTURE).await.unwrap();
        let first = mock.calls();
        let first_cells: usize = first.iter().map(|(o, d)| o * d).sum();

        // Mesmos pontos: tudo vem do cache.
        svc.get_matrix(&pts, FAR_FUTURE).await.unwrap();
        assert_eq!(mock.calls().len(), first.len());

        // Entrou um local novo: só os pares dele (e não a matriz 4×4 inteira).
        pts.push(pt(9.0, 0.0));
        let r = svc.get_matrix(&pts, FAR_FUTURE).await.unwrap();
        assert_eq!(r.seconds[3][0], 8000.0);
        let after: usize = mock.calls().iter().skip(first.len()).map(|(o, d)| o * d).sum();
        assert!(after < 16, "pediu {after} células (primeira vez: {first_cells})");
    }

    #[tokio::test]
    async fn falha_cai_no_proximo_e_depois_na_estimativa() {
        let bad = Mock::new("ruim", Mode::Fail);
        let good = Mock::new("bom", Mode::Ok);
        let r = service(vec![bad.clone(), good])
            .get_matrix(&[pt(1.0, 0.0), pt(2.0, 0.0)], FAR_FUTURE)
            .await
            .unwrap();
        assert_eq!(r.source, "bom");

        let r = service(vec![Mock::new("ruim", Mode::Fail)])
            .get_matrix(&[pt(38.7, -9.1), pt(38.8, -9.2)], FAR_FUTURE)
            .await
            .unwrap();
        assert_eq!(r.source, "estimativa");
        assert!(r.estimated);
        assert!(!r.traffic_aware);
        assert!(r.seconds[0][1] > 0.0);
    }

    #[tokio::test]
    async fn sem_caminho_nao_cai_na_estimativa() {
        let svc = service(vec![Mock::new("a", Mode::NoRoute), Mock::new("b", Mode::Ok)]);
        let err = svc
            .get_matrix(&[pt(1.0, 0.0), pt(2.0, 0.0)], FAR_FUTURE)
            .await
            .unwrap_err();
        assert!(matches!(err, MatrixError::NoRoute(_)));
    }

    #[tokio::test]
    async fn so_estimativa_quando_nao_ha_provedores() {
        let r = service(vec![])
            .get_matrix(&[pt(38.7, -9.1), pt(38.8, -9.2)], FAR_FUTURE)
            .await
            .unwrap();
        assert_eq!(r.source, "estimativa");
        assert_eq!(r.seconds[1][1], 0.0);
    }

    // ---- TomTom ----

    #[test]
    fn tomtom_corpo_agora_ao_vivo_e_futuro() {
        let o = [pt(38.7, -9.1)];
        let d = [pt(38.8, -9.2)];
        let body = tomtom_body(&o, &d, 1_000, 1_000, "live", None);
        assert_eq!(body["options"]["departAt"], "now");
        assert_eq!(body["options"]["traffic"], "live");
        assert_eq!(body["origins"][0]["point"]["latitude"], 38.7);
        let body = tomtom_body(&o, &d, 1_700_000_000_123, 0, "historical", None);
        assert_eq!(body["options"]["departAt"], "2023-11-14T22:13:20.123Z");
        let body = tomtom_body(&o, &d, 0, 0, "historical", Some(951_782_400_000));
        assert_eq!(body["options"]["departAt"], "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn tomtom_resposta_normal_e_sem_caminho() {
        let o = [pt(1.0, 1.0), pt(2.0, 2.0)];
        let d = [pt(3.0, 3.0)];
        let ok = r#"{"data":[
            {"originIndex":0,"destinationIndex":0,"routeSummary":{"travelTimeInSeconds":600,"lengthInMeters":5000}},
            {"originIndex":1,"destinationIndex":0,"routeSummary":{"travelTimeInSeconds":900}}]}"#;
        let (s, m) = parse_tomtom(ok, &o, &d).unwrap();
        assert_eq!(s, vec![vec![600.0], vec![900.0]]);
        assert_eq!(m[0][0], 5000.0);
        assert!(m[1][0].is_nan());

        let none = r#"{"data":[{"originIndex":1,"destinationIndex":0,
            "detailedError":{"innerError":{"code":"NO_ROUTE_FOUND"}}}]}"#;
        assert_eq!(
            parse_tomtom(none, &o, &d),
            Err(TomTomParseError::NoRoute(NoRoute {
                from: Some(o[1]),
                to: Some(d[0])
            }))
        );
        assert!(tomtom_says_no_route(none));
        assert!(!tomtom_says_no_route(ok));
        assert!(matches!(
            parse_tomtom("não é json", &o, &d),
            Err(TomTomParseError::Invalid(_))
        ));
    }

    // ---- OpenRouteService ----

    #[test]
    fn ors_corpo_e_resposta() {
        let o = [pt(38.7, -9.1)];
        let d = [pt(38.8, -9.2), pt(38.9, -9.3)];
        let body = ors_body(&o, &d);
        assert_eq!(body["locations"][0], json!([-9.1, 38.7]));
        assert_eq!(body["sources"], json!([0]));
        assert_eq!(body["destinations"], json!([1, 2]));

        let ok = r#"{"durations":[[601.4,900.6]],"distances":[[5000,7000]]}"#;
        let block = parse_ors(ok, &o, &d).unwrap();
        assert_eq!(block.seconds, vec![vec![601.0, 901.0]]);
        assert_eq!(block.meters.unwrap(), vec![vec![5000.0, 7000.0]]);

        let none = r#"{"durations":[[601,null]]}"#;
        assert!(matches!(
            parse_ors(none, &o, &d),
            Err(Attempt::Definitive(NoRoute { to: Some(_), .. }))
        ));
        assert!(matches!(parse_ors("{}", &o, &d), Err(Attempt::Failed(_))));
    }
}
