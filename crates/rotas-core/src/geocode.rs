//! Busca de endereços: Nominatim público (OSM) → TomTom Geocoding, mais as
//! sugestões enquanto a pessoa digita. Port de `src/lib/server/geocode.ts`,
//! `suggest.ts` e `src/lib/geocode-queries.ts` do site.
//!
//! Política do Nominatim (operations.osmfoundation.org/policies/nominatim):
//! no máximo 1 requisição por segundo, User-Agent identificando o app, sem
//! autocomplete e com cache dos resultados. Por isso a busca só acontece no
//! Enter/botão, passa por uma fila global e fica 30 dias em cache.

use std::collections::HashSet;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::cache::{Cache, CacheExt};
use crate::coords::{re, LatLng};
use crate::resilience::{with_policy, Attempt, CircuitBreaker, Policy, RateQueue};

// ---------- Consultas (do endereço completo até só a rua) ----------

static ABBREVIATIONS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"(?i)(?-u:\b)R\.\s*", "Rua "),
        (r"(?i)(?-u:\b)Av\.\s*", "Avenida "),
        (r"(?i)(?-u:\b)Tv\.\s*", "Travessa "),
        (r"(?i)(?-u:\b)Lg\.\s*", "Largo "),
        (r"(?i)(?-u:\b)P[çc]\.\s*", "Praça "),
        (r"(?i)(?-u:\b)Est\.\s*", "Estrada "),
        (r"(?i)(?-u:\b)C[çc]\.\s*", "Calçada "),
    ]
    .into_iter()
    .map(|(pattern, full)| (re(pattern), full))
    .collect()
});
static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static POSTAL: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*([0-9]{4}-[0-9]{3}|[0-9]{5}-?[0-9]{3}|[0-9]{4,6})(\s+[\p{L} .'-]+)?\s*$"));
static STREET: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)(?-u:\b)(rua|avenida|travessa|largo|praça|estrada|calçada|alameda|rodovia|street|st|road|rd|avenue|ave|calle|via|strasse|straße)(?-u:\b)",
    )
});
static ONLY_DIGITS: LazyLock<Regex> = LazyLock::new(|| re(r"^[0-9]+$"));

pub fn expand_abbreviations(s: &str) -> String {
    let mut out = s.to_owned();
    for (pattern, full) in ABBREVIATIONS.iter() {
        out = pattern.replace_all(&out, *full).into_owned();
    }
    SPACES.replace_all(&out, " ").trim().to_owned()
}

/// Um trecho que, sozinho, seria genérico demais (código postal, cidade, país).
fn is_too_generic(parts: &[&str]) -> bool {
    parts.is_empty()
        || parts.iter().all(|p| {
            POSTAL.is_match(p)
                || (!p.chars().any(|c| c.is_ascii_digit())
                    && !STREET.is_match(p)
                    && p.split(' ').count() <= 3)
        })
}

/// Gera as consultas, do mais completo ao mais simples (até só a rua). Nunca
/// reduz a consulta a só código postal ou só cidade, para não devolver um
/// ponto genérico.
pub fn geocode_queries(query: &str, max: usize) -> Vec<String> {
    let expanded = expand_abbreviations(query);
    let parts: Vec<&str> = expanded
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return Vec::new();
    }
    let mut out = vec![parts.join(", ")];
    // Tira o primeiro trecho (nome do estabelecimento etc.) a cada tentativa.
    for i in 1..parts.len() {
        if out.len() >= max {
            break;
        }
        let rest = &parts[i..];
        if is_too_generic(rest) {
            break;
        }
        out.push(rest.join(", "));
    }
    // Por último, só a rua (com número), se houver.
    if let Some(street) = parts.iter().find(|p| STREET.is_match(p)) {
        if out.len() < max && !out.iter().any(|o| o == street) {
            out.push((*street).to_owned());
        }
    }
    let mut seen = HashSet::new();
    out.retain(|q| seen.insert(q.clone()));
    out.truncate(max);
    out
}

/// Texto uniforme para busca e para a chave de cache.
pub fn normalize_query(query: &str) -> String {
    let nfc: String = query.nfc().collect();
    expand_abbreviations(&SPACES.replace_all(&nfc, " "))
}

// ---------- Tipos ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeocodeResult {
    pub lat: f64,
    pub lng: f64,
    pub label: String,
    /// De 0 a 1.
    pub confidence: f64,
    pub provider: String,
}

/// Área visível do mapa, usada como viés de localização.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Labeled {
    pub label: String,
    pub provider: String,
}

#[async_trait]
pub trait GeocodeProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn search(&self, query: &str, bbox: Option<BBox>) -> Result<Option<GeocodeResult>, Attempt<()>>;
    async fn reverse(&self, point: LatLng) -> Result<Option<String>, Attempt<()>>;
    /// Nome da zona (bairro ou freguesia, e a cidade) de um ponto.
    async fn area(&self, point: LatLng) -> Result<Option<String>, Attempt<()>>;
}

/// "Zona, Cidade", sem repetir quando os dois são iguais.
pub fn zone_label(zone: Option<&str>, city: Option<&str>) -> Option<String> {
    let z = zone.map(str::trim).filter(|s| !s.is_empty());
    let c = city.map(str::trim).filter(|s| !s.is_empty());
    match (z, c) {
        (Some(z), Some(c)) if !z.eq_ignore_ascii_case(c) && z.to_lowercase() != c.to_lowercase() => {
            Some(format!("{z}, {c}"))
        }
        (Some(z), _) => Some(z.to_owned()),
        (None, Some(c)) => Some(c.to_owned()),
        (None, None) => None,
    }
}

/// Primeiro dos campos que existe (como o `??` do JavaScript: texto vazio conta).
fn first_field<'a>(address: &'a Value, fields: &[&str]) -> Option<&'a str> {
    fields.iter().find_map(|f| address.get(f).and_then(Value::as_str))
}

/// Bairro (ou lugarejo, ou freguesia) e cidade, a partir do endereço do Nominatim.
pub fn nominatim_zone(address: &Value) -> Option<String> {
    let zone = first_field(
        address,
        &[
            "suburb",
            "quarter",
            "neighbourhood",
            "hamlet",
            "village",
            "city_district",
        ],
    );
    let city = first_field(address, &["city", "town", "municipality"]);
    zone_label(zone, city)
}

/// Rótulo curto: o nome do lugar ou os dois primeiros trechos do endereço.
pub fn short_label(display_name: &str, name: Option<&str>) -> String {
    let parts: Vec<&str> = display_name
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
        return match parts.iter().find(|p| **p != name && !ONLY_DIGITS.is_match(p)) {
            Some(extra) => format!("{name}, {extra}"),
            None => name.to_owned(),
        };
    }
    let two = parts.iter().take(2).copied().collect::<Vec<_>>().join(", ");
    if two.is_empty() {
        display_name.trim().to_owned()
    } else {
        two
    }
}

fn clamp01(n: f64) -> f64 {
    if n.is_finite() {
        n.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn number_field(item: &Value, field: &str) -> f64 {
    match item.get(field) {
        Some(Value::String(s)) => s.trim().parse().unwrap_or(f64::NAN),
        Some(v) => v.as_f64().unwrap_or(f64::NAN),
        None => f64::NAN,
    }
}

/// Como o `encodeURIComponent` do JavaScript.
const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

pub fn encode_component(s: &str) -> String {
    utf8_percent_encode(s, COMPONENT).to_string()
}

async fn get_json(
    client: &reqwest::Client,
    url: &str,
    headers: &[(&str, &str)],
) -> Result<Value, Attempt<()>> {
    let mut request = client.get(url);
    for (k, v) in headers {
        request = request.header(*k, *v);
    }
    let response = request
        .send()
        .await
        .map_err(|e| Attempt::Failed(e.without_url().to_string()))?;
    if !response.status().is_success() {
        return Err(Attempt::Failed(format!("HTTP {}", response.status().as_u16())));
    }
    response
        .json()
        .await
        .map_err(|e| Attempt::Failed(e.without_url().to_string()))
}

fn with_params(base: &str, params: &[(&str, String)]) -> String {
    match url::Url::parse_with_params(base, params) {
        Ok(u) => u.to_string(),
        Err(_) => base.to_owned(),
    }
}

// ---------- Nominatim ----------

pub fn parse_nominatim_search(data: &Value, query: &str) -> Option<GeocodeResult> {
    let item = data.as_array()?.first()?;
    let point = LatLng::new(number_field(item, "lat"), number_field(item, "lon"));
    if !point.is_valid() {
        return None;
    }
    let display = item.get("display_name").and_then(Value::as_str).unwrap_or(query);
    Some(GeocodeResult {
        lat: point.lat,
        lng: point.lng,
        label: short_label(display, item.get("name").and_then(Value::as_str)),
        confidence: clamp01(item.get("importance").and_then(Value::as_f64).unwrap_or(0.5)),
        provider: "nominatim".into(),
    })
}

pub fn parse_nominatim_reverse(data: &Value) -> Option<String> {
    if data.get("error").is_some() {
        return None;
    }
    let display = data
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty())?;
    Some(short_label(display, data.get("name").and_then(Value::as_str)))
}

pub struct Nominatim {
    user_agent: String,
    client: reqwest::Client,
    queue: Arc<RateQueue>,
}

impl Nominatim {
    /// `user_agent` precisa identificar o app (a política do Nominatim exige).
    pub fn new(user_agent: impl Into<String>, client: reqwest::Client) -> Self {
        Self {
            user_agent: user_agent.into(),
            client,
            queue: Arc::new(RateQueue::new(Duration::from_millis(1100))),
        }
    }

    async fn get(&self, path: &str, params: &[(&str, String)]) -> Result<Value, Attempt<()>> {
        let url = with_params(&format!("https://nominatim.openstreetmap.org/{path}"), params);
        let headers = [
            ("User-Agent", self.user_agent.as_str()),
            ("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.5"),
        ];
        self.queue.run(|| get_json(&self.client, &url, &headers)).await
    }
}

#[async_trait]
impl GeocodeProvider for Nominatim {
    fn name(&self) -> &str {
        "nominatim"
    }

    async fn search(&self, query: &str, bbox: Option<BBox>) -> Result<Option<GeocodeResult>, Attempt<()>> {
        let mut params = vec![
            ("format", "jsonv2".to_owned()),
            ("limit", "1".into()),
            ("q", query.to_owned()),
        ];
        // viewbox = lon1,lat1,lon2,lat2. Sem bounded=1 ele só dá preferência à área.
        if let Some(b) = bbox {
            params.push((
                "viewbox",
                format!("{},{},{},{}", b.west, b.north, b.east, b.south),
            ));
        }
        Ok(parse_nominatim_search(&self.get("search", &params).await?, query))
    }

    async fn reverse(&self, point: LatLng) -> Result<Option<String>, Attempt<()>> {
        let params = [
            ("format", "jsonv2".to_owned()),
            ("lat", point.lat.to_string()),
            ("lon", point.lng.to_string()),
            ("zoom", "18".into()),
        ];
        Ok(parse_nominatim_reverse(&self.get("reverse", &params).await?))
    }

    async fn area(&self, point: LatLng) -> Result<Option<String>, Attempt<()>> {
        // zoom 14 = nível de bairro; o reverse já traz os detalhes do endereço.
        let params = [
            ("format", "jsonv2".to_owned()),
            ("lat", point.lat.to_string()),
            ("lon", point.lng.to_string()),
            ("zoom", "14".into()),
            ("addressdetails", "1".into()),
        ];
        let data = self.get("reverse", &params).await?;
        if data.get("error").is_some() {
            return Ok(None);
        }
        Ok(data.get("address").and_then(nominatim_zone))
    }
}

// ---------- TomTom ----------

pub fn parse_tomtom_search(data: &Value, query: &str) -> Option<GeocodeResult> {
    let first = data.pointer("/results/0")?;
    let point = LatLng::new(
        first
            .pointer("/position/lat")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN),
        first
            .pointer("/position/lon")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN),
    );
    if !point.is_valid() {
        return None;
    }
    let address = first
        .pointer("/address/freeformAddress")
        .and_then(Value::as_str)
        .unwrap_or(query);
    Some(GeocodeResult {
        lat: point.lat,
        lng: point.lng,
        label: short_label(address, None),
        confidence: clamp01(
            first
                .pointer("/matchConfidence/score")
                .and_then(Value::as_f64)
                .unwrap_or(0.5),
        ),
        provider: "tomtom".into(),
    })
}

pub struct TomTomGeocoder {
    api_key: String,
    client: reqwest::Client,
}

impl TomTomGeocoder {
    pub fn new(api_key: impl Into<String>, client: reqwest::Client) -> Self {
        Self {
            api_key: api_key.into(),
            client,
        }
    }

    async fn reverse_address(&self, point: LatLng, radius: u32) -> Result<Option<Value>, Attempt<()>> {
        let url = with_params(
            &format!(
                "https://api.tomtom.com/search/2/reverseGeocode/{},{}.json",
                point.lat, point.lng
            ),
            &[
                ("key", self.api_key.clone()),
                ("language", "pt-BR".into()),
                ("radius", radius.to_string()),
            ],
        );
        let data = get_json(&self.client, &url, &[]).await?;
        Ok(data.pointer("/addresses/0/address").cloned())
    }
}

#[async_trait]
impl GeocodeProvider for TomTomGeocoder {
    fn name(&self) -> &str {
        "tomtom"
    }

    async fn search(&self, query: &str, bbox: Option<BBox>) -> Result<Option<GeocodeResult>, Attempt<()>> {
        let mut params = vec![
            ("key", self.api_key.clone()),
            ("limit", "1".into()),
            ("language", "pt-BR".into()),
        ];
        if let Some(b) = bbox {
            // lat/lon sem radius apenas dão preferência à região.
            params.push(("lat", ((b.north + b.south) / 2.0).to_string()));
            params.push(("lon", ((b.east + b.west) / 2.0).to_string()));
        }
        let url = with_params(
            &format!(
                "https://api.tomtom.com/search/2/geocode/{}.json",
                encode_component(query)
            ),
            &params,
        );
        Ok(parse_tomtom_search(
            &get_json(&self.client, &url, &[]).await?,
            query,
        ))
    }

    async fn reverse(&self, point: LatLng) -> Result<Option<String>, Attempt<()>> {
        let address = self.reverse_address(point, 100).await?;
        Ok(address
            .and_then(|a| {
                a.get("freeformAddress")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .filter(|a| !a.is_empty())
            .map(|a| short_label(&a, None)))
    }

    async fn area(&self, point: LatLng) -> Result<Option<String>, Attempt<()>> {
        let address = self.reverse_address(point, 200).await?;
        // municipalitySubdivision é a freguesia (Portugal) ou o bairro (Brasil).
        Ok(address.and_then(|a| {
            zone_label(
                a.get("municipalitySubdivision").and_then(Value::as_str),
                a.get("municipality").and_then(Value::as_str),
            )
        }))
    }
}

// ---------- Cadeia ----------

const GEOCODE_TTL: Duration = Duration::from_secs(30 * 24 * 3600);

pub struct Geocoder {
    providers: Vec<Arc<dyn GeocodeProvider>>,
    cache: Arc<dyn Cache>,
    policy: Policy,
    /// Quantas variações do endereço tentar por provedor (do completo até só a rua).
    max_variants: usize,
    breakers: Vec<CircuitBreaker>,
}

/// `Math.round` do JavaScript (meio para cima).
fn js_round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

impl Geocoder {
    pub fn new(providers: Vec<Arc<dyn GeocodeProvider>>, cache: Arc<dyn Cache>) -> Self {
        let breakers = providers.iter().map(|p| CircuitBreaker::new(p.name())).collect();
        Self {
            providers,
            cache,
            policy: Policy::default(),
            max_variants: 3,
            breakers,
        }
    }

    pub fn with_policy(mut self, policy: Policy) -> Self {
        self.policy = policy;
        self
    }

    /// Um provedor que falha (erro, tempo esgotado, circuito aberto) ou que não
    /// encontra nada passa a vez para o próximo.
    pub async fn search(&self, raw_query: &str, bbox: Option<BBox>) -> Option<GeocodeResult> {
        let query = normalize_query(raw_query);
        if query.is_empty() {
            return None;
        }
        // O viés muda o resultado, então entra (arredondado) na chave.
        let area = bbox.map_or("-".to_owned(), |b| {
            format!(
                "{},{}",
                js_round((b.north + b.south) / 2.0),
                js_round((b.east + b.west) / 2.0)
            )
        });
        let key = format!("geo:v1:{}|{area}", query.to_lowercase());
        if let Some(cached) = self.cache.get::<GeocodeResult>(&key) {
            return Some(cached);
        }

        let variants = geocode_queries(&query, self.max_variants);
        for (provider, breaker) in self.providers.iter().zip(&self.breakers) {
            for variant in &variants {
                match with_policy(breaker, self.policy, || provider.search(variant, bbox)).await {
                    Ok(Some(found)) => {
                        self.cache.set(&key, &found, GEOCODE_TTL);
                        return Some(found);
                    }
                    Ok(None) => {}
                    // Falhou: passa para o próximo provedor.
                    Err(_) => break,
                }
            }
        }
        None
    }

    pub async fn reverse(&self, point: LatLng) -> Option<Labeled> {
        self.reverse_like("rev:v1", point, |p| p.reverse(point)).await
    }

    /// Nome da zona (bairro/freguesia, cidade) de um ponto.
    pub async fn area(&self, point: LatLng) -> Option<Labeled> {
        self.reverse_like("area:v1", point, |p| p.area(point)).await
    }

    async fn reverse_like<'a, F, Fut>(&'a self, prefix: &str, point: LatLng, ask: F) -> Option<Labeled>
    where
        F: Fn(&'a dyn GeocodeProvider) -> Fut,
        Fut: std::future::Future<Output = Result<Option<String>, Attempt<()>>> + 'a,
    {
        let key = format!("{prefix}:{:.5},{:.5}", point.lat, point.lng);
        if let Some(cached) = self.cache.get::<Labeled>(&key) {
            return Some(cached);
        }
        for (provider, breaker) in self.providers.iter().zip(&self.breakers) {
            if let Ok(Some(label)) = with_policy(breaker, self.policy, || ask(provider.as_ref())).await {
                let value = Labeled {
                    label,
                    provider: provider.name().to_owned(),
                };
                self.cache.set(&key, &value, GEOCODE_TTL);
                return Some(value);
            }
        }
        None
    }
}

// ---------- Sugestões enquanto digita ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Suggestion {
    pub lat: f64,
    pub lng: f64,
    /// Linha principal: nome do lugar ou rua.
    pub label: String,
    /// Linha de apoio: bairro/freguesia, código postal e cidade.
    pub detail: String,
}

const SUGGEST_TTL: Duration = Duration::from_secs(24 * 3600);

/// Converte um resultado da TomTom em duas linhas legíveis.
pub fn to_suggestion(result: &Value) -> Option<Suggestion> {
    let point = LatLng::new(
        result
            .pointer("/position/lat")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN),
        result
            .pointer("/position/lon")
            .and_then(Value::as_f64)
            .unwrap_or(f64::NAN),
    );
    if !point.is_valid() {
        return None;
    }
    let text = |path: &str| {
        result
            .pointer(path)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let free = text("/address/freeformAddress").unwrap_or("");
    let mut pieces_iter = free.split(',').map(str::trim).filter(|p| !p.is_empty());
    let first = pieces_iter.next().unwrap_or("");
    let rest: Vec<&str> = pieces_iter.collect();
    let poi = text("/poi/name");
    let label = poi
        .or(Some(first).filter(|f| !f.is_empty()))
        .or(text("/address/municipality"))
        .unwrap_or("");
    if label.is_empty() {
        return None;
    }
    let pieces: Vec<&str> = if poi.is_some() { vec![free] } else { rest };
    let zone = text("/address/municipalitySubdivision");
    let joined = pieces.join(" ");
    let mut detail: Vec<&str> = Vec::new();
    if let Some(z) = zone.filter(|z| !joined.contains(z)) {
        detail.push(z);
    }
    detail.extend(pieces.iter().filter(|p| !p.is_empty()));
    Some(Suggestion {
        lat: point.lat,
        lng: point.lng,
        label: label.to_owned(),
        detail: detail.join(", "),
    })
}

pub struct TomTomSuggest {
    api_key: String,
    client: reqwest::Client,
    cache: Arc<dyn Cache>,
    breaker: CircuitBreaker,
}

impl TomTomSuggest {
    /// O Nominatim não entra aqui: a política de uso dele proíbe autocompletar.
    /// Cada pedido gasta cota da TomTom, então a interface espera a pessoa parar
    /// de digitar e só pede a partir de 3 letras.
    pub fn new(api_key: impl Into<String>, client: reqwest::Client, cache: Arc<dyn Cache>) -> Self {
        Self {
            api_key: api_key.into(),
            client,
            cache,
            breaker: CircuitBreaker::new("tomtom-sugestoes"),
        }
    }

    pub async fn suggest(&self, raw_query: &str, near: Option<LatLng>) -> Vec<Suggestion> {
        let nfc: String = raw_query.nfc().collect();
        let query = SPACES.replace_all(&nfc, " ").trim().to_owned();
        if query.chars().count() < 3 {
            return Vec::new();
        }
        let area = near.map_or("-".to_owned(), |n| format!("{:.1},{:.1}", n.lat, n.lng));
        let key = format!("sug:v1:{}|{area}", query.to_lowercase());
        if let Some(cached) = self.cache.get::<Vec<Suggestion>>(&key) {
            return cached;
        }

        let mut params = vec![
            ("key", self.api_key.clone()),
            ("typeahead", "true".into()),
            ("limit", "6".into()),
            ("language", "pt-BR".into()),
        ];
        if let Some(n) = near {
            // lat/lon sem radius só dão preferência à região visível do mapa.
            params.push(("lat", n.lat.to_string()));
            params.push(("lon", n.lng.to_string()));
        }
        let url = with_params(
            &format!(
                "https://api.tomtom.com/search/2/search/{}.json",
                encode_component(&query)
            ),
            &params,
        );
        // Sugestão velha não serve: sem nova tentativa e com tempo curto.
        let policy = Policy {
            timeout: Duration::from_secs(4),
            retries: 0,
        };
        let Ok(data) = with_policy(&self.breaker, policy, || get_json(&self.client, &url, &[])).await else {
            return Vec::new();
        };

        let mut seen = HashSet::new();
        let list: Vec<Suggestion> = data
            .get("results")
            .and_then(Value::as_array)
            .map(|results| {
                results
                    .iter()
                    .filter_map(to_suggestion)
                    .filter(|s| seen.insert(format!("{}|{}", s.label, s.detail).to_lowercase()))
                    .collect()
            })
            .unwrap_or_default();
        self.cache.set(&key, &list, SUGGEST_TTL);
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryCache;
    use serde_json::json;
    use std::sync::Mutex;

    #[test]
    fn abreviacoes() {
        assert_eq!(expand_abbreviations("R. Augusta, 100"), "Rua Augusta, 100");
        assert_eq!(expand_abbreviations("Av.  Paulista"), "Avenida Paulista");
        assert_eq!(expand_abbreviations("Pç. do Comércio"), "Praça do Comércio");
        assert_eq!(
            expand_abbreviations("Tv. A, Lg. B, Est. C, Cç. D"),
            "Travessa A, Largo B, Estrada C, Calçada D"
        );
        // Só a abreviação inteira: "Mar." não vira nada.
        assert_eq!(expand_abbreviations("Rio Mar. Azul"), "Rio Mar. Azul");
    }

    #[test]
    fn consultas_do_completo_ate_a_rua() {
        assert_eq!(
            geocode_queries("Restaurante X, Rua das Flores 10, 1200-195 Lisboa", 5),
            [
                "Restaurante X, Rua das Flores 10, 1200-195 Lisboa",
                "Rua das Flores 10, 1200-195 Lisboa",
                // Por último, só a rua com o número.
                "Rua das Flores 10"
            ]
        );
        // Nunca fica só com cidade ou código postal.
        assert_eq!(geocode_queries("Café Y, Lisboa", 5), ["Café Y, Lisboa"]);
        assert_eq!(
            geocode_queries("Rua A 5, 1000-001, Lisboa", 1),
            ["Rua A 5, 1000-001, Lisboa"]
        );
        assert!(geocode_queries("  , ", 5).is_empty());
        // Sem repetir, com a rua no fim.
        let q = geocode_queries("Loja, Av. Brasil 100, Bairro Novo Centro Sul, São Paulo", 5);
        assert_eq!(
            q[0],
            "Loja, Avenida Brasil 100, Bairro Novo Centro Sul, São Paulo"
        );
        assert!(q.contains(&"Avenida Brasil 100".to_owned()));
        assert_eq!(q.len(), q.iter().collect::<HashSet<_>>().len());
    }

    #[test]
    fn normaliza_unicode_e_espacos() {
        // "é" decomposto (e + acento) vira o caractere único.
        assert_eq!(
            normalize_query("Bele\u{0301}m   R.  Augusta "),
            "Belém Rua Augusta"
        );
    }

    #[test]
    fn rotulos_e_zonas() {
        assert_eq!(
            short_label(
                "Torre de Belém, Avenida Brasília, Lisboa, Portugal",
                Some("Torre de Belém")
            ),
            "Torre de Belém, Avenida Brasília"
        );
        assert_eq!(short_label("12, Rua X, Lisboa", Some("12")), "12, Rua X");
        assert_eq!(short_label("Rua X, Lisboa, Portugal", None), "Rua X, Lisboa");
        assert_eq!(short_label("  Só um  ", None), "Só um");
        assert_eq!(
            zone_label(Some("Belém"), Some("Lisboa")).as_deref(),
            Some("Belém, Lisboa")
        );
        assert_eq!(
            zone_label(Some("Lisboa"), Some("lisboa")).as_deref(),
            Some("Lisboa")
        );
        assert_eq!(zone_label(None, Some("Porto")).as_deref(), Some("Porto"));
        assert_eq!(zone_label(Some(" "), None), None);
        let address = json!({ "neighbourhood": "Moema", "city": "São Paulo", "suburb": "Itaim" });
        assert_eq!(nominatim_zone(&address).as_deref(), Some("Itaim, São Paulo"));
    }

    #[test]
    fn nominatim_busca_e_reverso() {
        let data = json!([{ "lat": "38.6916", "lon": "-9.2160", "name": "Torre de Belém",
            "display_name": "Torre de Belém, Lisboa, Portugal", "importance": 0.8 }]);
        let r = parse_nominatim_search(&data, "torre").unwrap();
        assert_eq!(
            (r.lat, r.lng, r.provider.as_str()),
            (38.6916, -9.216, "nominatim")
        );
        assert_eq!(r.label, "Torre de Belém, Lisboa");
        assert_eq!(r.confidence, 0.8);
        assert_eq!(parse_nominatim_search(&json!([]), "x"), None);
        assert_eq!(
            parse_nominatim_search(&json!([{ "lat": "abc", "lon": "1" }]), "x"),
            None
        );
        assert_eq!(
            parse_nominatim_search(&json!([{ "lat": "95", "lon": "1" }]), "x"),
            None
        );
        assert_eq!(parse_nominatim_reverse(&json!({ "error": "x" })), None);
        assert_eq!(
            parse_nominatim_reverse(&json!({ "display_name": "Rua A, Lisboa, Portugal" })).as_deref(),
            Some("Rua A, Lisboa")
        );
    }

    #[test]
    fn tomtom_busca() {
        let data = json!({ "results": [{ "position": { "lat": 38.7, "lon": -9.1 },
            "address": { "freeformAddress": "Rua A 5, Lisboa" }, "matchConfidence": { "score": 7.0 } }] });
        let r = parse_tomtom_search(&data, "q").unwrap();
        assert_eq!(r.label, "Rua A 5, Lisboa");
        assert_eq!(r.confidence, 1.0); // limitada a 1
        assert_eq!(parse_tomtom_search(&json!({ "results": [] }), "q"), None);
    }

    #[test]
    fn encode_igual_ao_javascript() {
        assert_eq!(
            encode_component("Praça São João, nº 5 (A)"),
            "Pra%C3%A7a%20S%C3%A3o%20Jo%C3%A3o%2C%20n%C2%BA%205%20(A)"
        );
        assert_eq!(encode_component("a/b?c=d&e"), "a%2Fb%3Fc%3Dd%26e");
    }

    #[test]
    fn sugestao_de_endereco_e_de_lugar() {
        let rua = json!({ "position": { "lat": 38.7, "lon": -9.1 },
            "address": { "freeformAddress": "Rua A 5, 1200-195 Lisboa, Portugal", "municipalitySubdivision": "Misericórdia" } });
        let s = to_suggestion(&rua).unwrap();
        assert_eq!(s.label, "Rua A 5");
        assert_eq!(s.detail, "Misericórdia, 1200-195 Lisboa, Portugal");

        let poi = json!({ "position": { "lat": 38.7, "lon": -9.1 }, "poi": { "name": "Café Z" },
            "address": { "freeformAddress": "Rua B 1, Lisboa" } });
        let s = to_suggestion(&poi).unwrap();
        assert_eq!(
            (s.label.as_str(), s.detail.as_str()),
            ("Café Z", "Rua B 1, Lisboa")
        );

        assert_eq!(
            to_suggestion(&json!({ "position": { "lat": 99.0, "lon": 0.0 } })),
            None
        );
        assert_eq!(
            to_suggestion(&json!({ "position": { "lat": 1.0, "lon": 1.0 } })),
            None
        );
    }

    // ---- cadeia ----

    struct Mock {
        name: &'static str,
        /// A consulta que o provedor "sabe" responder.
        knows: &'static str,
        fail: bool,
        queries: Mutex<Vec<String>>,
    }

    impl Mock {
        fn new(name: &'static str, knows: &'static str, fail: bool) -> Arc<Self> {
            Arc::new(Self {
                name,
                knows,
                fail,
                queries: Mutex::new(Vec::new()),
            })
        }
    }

    #[async_trait]
    impl GeocodeProvider for Mock {
        fn name(&self) -> &str {
            self.name
        }
        async fn search(&self, query: &str, _: Option<BBox>) -> Result<Option<GeocodeResult>, Attempt<()>> {
            self.queries.lock().unwrap().push(query.to_owned());
            if self.fail {
                return Err(Attempt::Failed("rede".into()));
            }
            Ok((query == self.knows).then(|| GeocodeResult {
                lat: 1.0,
                lng: 2.0,
                label: query.into(),
                confidence: 0.9,
                provider: self.name.into(),
            }))
        }
        async fn reverse(&self, _: LatLng) -> Result<Option<String>, Attempt<()>> {
            if self.fail {
                Err(Attempt::Failed("x".into()))
            } else {
                Ok(Some(format!("rua de {}", self.name)))
            }
        }
        async fn area(&self, _: LatLng) -> Result<Option<String>, Attempt<()>> {
            Ok(None)
        }
    }

    fn geocoder(providers: Vec<Arc<dyn GeocodeProvider>>) -> Geocoder {
        Geocoder::new(providers, Arc::new(MemoryCache::new(100))).with_policy(Policy {
            timeout: Duration::from_secs(1),
            retries: 0,
        })
    }

    #[tokio::test]
    async fn tenta_as_variacoes_e_guarda_no_cache() {
        let a = Mock::new("a", "Rua das Flores 10, Lisboa", false);
        let g = geocoder(vec![a.clone()]);
        let found = g.search("Loja, R. das Flores 10, Lisboa", None).await.unwrap();
        assert_eq!(found.provider, "a");
        assert_eq!(a.queries.lock().unwrap().len(), 2); // completo (não achou) → sem o nome da loja
                                                        // Segunda vez: do cache, sem perguntar de novo.
        g.search("Loja,   R. das Flores 10, Lisboa", None).await.unwrap();
        assert_eq!(a.queries.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn falha_passa_a_vez_e_nao_achar_tambem() {
        let bad = Mock::new("ruim", "x", true);
        let good = Mock::new("bom", "Rua A 1", false);
        let g = geocoder(vec![bad.clone(), good]);
        assert_eq!(g.search("Rua A 1", None).await.unwrap().provider, "bom");
        // Provedor que falha é tentado uma vez só por busca (não uma vez por variação).
        assert_eq!(bad.queries.lock().unwrap().len(), 1);

        let none = geocoder(vec![Mock::new("a", "outra coisa", false)]);
        assert_eq!(none.search("Rua A 1", None).await, None);
        assert_eq!(none.search("   ", None).await, None);
    }

    #[tokio::test]
    async fn viés_da_area_entra_na_chave() {
        let a = Mock::new("a", "Rua A 1", false);
        let g = geocoder(vec![a.clone()]);
        let bbox = BBox {
            west: -10.0,
            south: 38.0,
            east: -9.0,
            north: 39.0,
        };
        g.search("Rua A 1", None).await.unwrap();
        g.search("Rua A 1", Some(bbox)).await.unwrap();
        assert_eq!(a.queries.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn reverso_usa_o_primeiro_que_responde() {
        let g = geocoder(vec![Mock::new("ruim", "", true), Mock::new("bom", "", false)]);
        let p = LatLng::new(38.7, -9.1);
        assert_eq!(
            g.reverse(p).await,
            Some(Labeled {
                label: "rua de bom".into(),
                provider: "bom".into()
            })
        );
        assert_eq!(g.area(p).await, None);
    }
}
