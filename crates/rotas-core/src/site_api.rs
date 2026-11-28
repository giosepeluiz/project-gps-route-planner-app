//! Conversa com o servidor do próprio Planejador de Rotas (https://rotas.arqueirover.de).
//!
//! As chaves dos serviços (TomTom, Google, IA, e-mail) ficam só no servidor: o app nunca as
//! tem. Daqui saem apenas pedidos simples, sempre para o endereço fixo do site (nunca um
//! endereço que veio de fora), com limite de tempo e de tamanho da resposta:
//!
//! - `GET /api/suggest`: sugestões de endereço enquanto a pessoa digita (a texto digitado
//!   e a região do mapa vão ao servidor, como no site);
//! - `GET /api/status`: se o envio de estatísticas está ligado;
//! - `POST /api/trip-report`: as estatísticas anônimas da viagem, só com o consentimento da
//!   pessoa (a regra do site: números e dados técnicos do aparelho, sem lugares nem textos).

use std::time::Duration;

use serde_json::Value;

use crate::ai::{AiTier, ReviewInput, ReviewResult};
use crate::coords::LatLng;
use crate::geocode::Suggestion;
use crate::geometry::{smooth_line, RouteLeg};
use crate::matrix::NoRoute;
use crate::plan::{dwell_seconds_of, TimeMode};
use crate::planner::{ArrivalInfo, PlanPoint, PlanRequest, PlanResponse, PlanSource};
use crate::timefmt::{iso_utc, parse_iso_ms};

/// Endereço fixo do servidor. Não vem de configuração nem de links.
pub const SITE_ORIGIN: &str = "https://rotas.arqueirover.de";
const TIMEOUT: Duration = Duration::from_secs(8);
/// O plano pode consultar vários serviços no servidor, e a IA leva alguns segundos.
const PLAN_TIMEOUT: Duration = Duration::from_secs(20);
const AI_TIMEOUT: Duration = Duration::from_secs(20);
/// Resposta maior que isto é recusada (o servidor responde coisas pequenas).
const MAX_BODY_BYTES: usize = 256 * 1024;
const MAX_SUGGESTIONS: usize = 8;

/// O que aconteceu com o envio do relatório.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportOutcome {
    Sent,
    /// O servidor não tem o envio ligado (503).
    Unavailable,
    /// Muitos envios (429): vale esperar o intervalo.
    TooMany,
    /// Viagem pequena demais para valer como estatística (422).
    Trivial,
    Failed,
}

/// Traduz o código HTTP da resposta do servidor.
pub fn outcome_of_status(status: u16) -> ReportOutcome {
    match status {
        200 | 202 => ReportOutcome::Sent,
        503 => ReportOutcome::Unavailable,
        429 => ReportOutcome::TooMany,
        422 => ReportOutcome::Trivial,
        _ => ReportOutcome::Failed,
    }
}

/// Lê `{ "suggestions": [{ label, detail, lat, lng }] }`; ignora o que não vier completo ou
/// com coordenadas fora do mundo.
pub fn parse_suggestions(body: &Value) -> Vec<Suggestion> {
    body.get("suggestions")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let label = item.get("label")?.as_str()?.trim();
                    let lat = item.get("lat")?.as_f64()?;
                    let lng = item.get("lng")?.as_f64()?;
                    if label.is_empty() || !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lng)
                    {
                        return None;
                    }
                    let detail = item.get("detail").and_then(Value::as_str).unwrap_or("").trim();
                    Some(Suggestion {
                        lat,
                        lng,
                        label: label.chars().take(160).collect(),
                        detail: detail.chars().take(200).collect(),
                    })
                })
                .take(MAX_SUGGESTIONS)
                .collect()
        })
        .unwrap_or_default()
}

/// Resposta de `POST /api/plan` do site (os mesmos números do plano do app, com as datas em ISO).
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SitePlan {
    order: Vec<String>,
    leg_seconds: Vec<f64>,
    total_seconds: f64,
    #[serde(default)]
    dwell_seconds: f64,
    #[serde(default)]
    typed_seconds: f64,
    #[serde(default)]
    best_seconds: f64,
    #[serde(default)]
    exact: bool,
    #[serde(default)]
    locked_count: usize,
    depart_at: String,
    arrive_at: String,
    source: SiteSource,
    #[serde(default)]
    street_legs: Option<Vec<RouteLeg>>,
    #[serde(default)]
    street_source: Option<String>,
    #[serde(default)]
    checked_seconds: Option<f64>,
    #[serde(default)]
    arrival: Option<SiteArrival>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct SiteSource {
    name: String,
    label: String,
    #[serde(default)]
    traffic_aware: bool,
    #[serde(default)]
    estimated: bool,
}

#[derive(Debug, serde::Deserialize)]
struct SiteArrival {
    iterations: usize,
    converged: bool,
}

/// Por que o servidor não devolveu um plano.
#[derive(Debug, Clone, PartialEq)]
pub enum SitePlanError {
    /// Os locais são válidos, mas não há caminho de carro entre eles (422).
    NoRoute(NoRoute),
    /// Sem rede, servidor fora do ar ou resposta que não deu para usar: o app planeja sozinho.
    Unavailable,
}

/// Plano do site → plano do app. O servidor não conhece as pausas para descanso (elas vivem no
/// app): entram aqui, empurrando a chegada (ou, no "Chegar até", a saída).
fn plan_from_site(site: SitePlan, request: &PlanRequest) -> Option<PlanResponse> {
    let legs = site.leg_seconds.len();
    let stops = request.stops.len();
    let expected = stops + usize::from(request.round_trip || request.end.is_some());
    if site.order.len() != stops
        || legs != expected
        || site.street_legs.as_ref().is_some_and(|l| l.len() != legs)
    {
        return None;
    }
    if !site.total_seconds.is_finite() || !site.leg_seconds.iter().all(|s| s.is_finite() && *s >= 0.0) {
        return None;
    }
    let break_seconds = if request.break_seconds.is_finite() {
        request.break_seconds.max(0.0)
    } else {
        0.0
    };
    let depart = parse_iso_ms(&site.depart_at)?;
    let arrive = parse_iso_ms(&site.arrive_at)?;
    let extra_ms = (break_seconds * 1000.0).round() as i64;
    let anchor_pos = (request.mode == TimeMode::Arrive)
        .then(|| {
            request
                .arrive_stop
                .as_ref()
                .and_then(|id| site.order.iter().position(|o| o == id))
        })
        .flatten();
    let (depart_at_ms, arrive_at_ms) = if let Some(position) = anchor_pos {
        // "Chegar até" numa parada específica: a hora pedida vale na chegada a essa parada,
        // descontando os trechos, pausas e permanências anteriores; o restante segue depois.
        let mut seconds_to_anchor = 0.0;
        for (leg, &sec) in site.leg_seconds.iter().take(position + 1).enumerate() {
            seconds_to_anchor += sec;
            seconds_to_anchor += request
                .break_legs
                .get(&leg)
                .copied()
                .filter(|b| b.is_finite())
                .unwrap_or(0.0)
                .max(0.0);
        }
        for stop_id in &site.order[..position] {
            if let Some(stop) = request.stops.iter().find(|s| &s.id == stop_id) {
                seconds_to_anchor += dwell_seconds_of(stop.dwell_min.unwrap_or(0.0));
            }
        }
        let target_ms = request.at_ms.unwrap_or(arrive);
        let dep = target_ms - (seconds_to_anchor * 1000.0).round() as i64;
        let total_ms = ((site.total_seconds + site.dwell_seconds + break_seconds) * 1000.0).round() as i64;
        (dep, dep + total_ms)
    } else {
        match request.mode {
            TimeMode::Depart => (depart, arrive + extra_ms),
            TimeMode::Arrive => (depart - extra_ms, arrive),
        }
    };
    Some(PlanResponse {
        order: site.order,
        leg_seconds: site.leg_seconds,
        total_seconds: site.total_seconds,
        dwell_seconds: site.dwell_seconds,
        break_seconds,
        typed_seconds: site.typed_seconds,
        best_seconds: site.best_seconds,
        exact: site.exact,
        locked_count: site.locked_count,
        depart_at_ms,
        arrive_at_ms,
        source: PlanSource {
            name: site.source.name,
            label: site.source.label,
            traffic_aware: site.source.traffic_aware,
            estimated: site.source.estimated,
        },
        street_legs: site.street_legs.map(|legs| {
            legs.into_iter()
                .map(|mut leg| {
                    leg.coordinates = smooth_line(&leg.coordinates);
                    leg
                })
                .collect()
        }),
        street_source: site.street_source,
        checked_seconds: site.checked_seconds,
        arrival: site.arrival.map(|a| ArrivalInfo {
            iterations: a.iterations,
            converged: a.converged,
        }),
    })
}

/// Corpo de `POST /api/plan`: só ids, coordenadas e o que o servidor pede (nada de nomes).
fn plan_body(request: &PlanRequest) -> Value {
    let point = |p: &PlanPoint, with_dwell: bool| {
        let mut v = serde_json::json!({ "id": p.id, "lat": p.lat, "lng": p.lng });
        if with_dwell {
            let minutes = p
                .dwell_min
                .filter(|m| m.is_finite())
                .unwrap_or(0.0)
                .round()
                .clamp(0.0, 720.0);
            v["dwellMin"] = Value::from(minutes as i64);
        }
        v
    };
    let end = if request.round_trip {
        None
    } else {
        request.end.as_ref()
    };
    let mut body = serde_json::json!({
        "start": point(&request.start, false),
        "stops": request.stops.iter().map(|s| point(s, true)).collect::<Vec<_>>(),
        "end": end.map(|e| point(e, false)),
        "roundTrip": request.round_trip,
        "locks": request.locks,
        "mode": if request.mode == TimeMode::Arrive { "arrive" } else { "depart" },
        "at": request.at_ms.map(iso_utc),
    });
    if request.avoid_tolls {
        body["avoidTolls"] = Value::Bool(true);
    }
    if let Some(h) = request.heading.filter(|h| h.is_finite()) {
        body["heading"] = Value::from(h.rem_euclid(360.0));
    }
    body
}

/// E-mail simples: uma arroba, texto dos dois lados, um ponto no domínio, sem espaços nem
/// quebras de linha. O servidor confere de novo.
pub fn is_plausible_email(email: &str) -> bool {
    let email = email.trim();
    if email.is_empty() || email.len() > 254 || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
        }
        None => false,
    }
}

#[derive(Clone)]
pub struct SiteApi {
    client: reqwest::Client,
    origin: String,
}

impl SiteApi {
    pub fn new(client: reqwest::Client) -> Self {
        Self {
            client,
            origin: SITE_ORIGIN.to_owned(),
        }
    }

    /// Só para testes com um servidor local.
    #[cfg(test)]
    fn with_origin(client: reqwest::Client, origin: &str) -> Self {
        Self {
            client,
            origin: origin.to_owned(),
        }
    }

    async fn json(&self, response: reqwest::Response) -> Option<Value> {
        if response
            .content_length()
            .is_some_and(|n| n as usize > MAX_BODY_BYTES)
        {
            return None;
        }
        let bytes = response.bytes().await.ok()?;
        if bytes.len() > MAX_BODY_BYTES {
            return None;
        }
        serde_json::from_slice(&bytes).ok()
    }

    /// Sugestões de endereço. Falha de rede ou resposta estranha = lista vazia.
    pub async fn suggest(&self, query: &str, near: Option<LatLng>) -> Vec<Suggestion> {
        let query = query.trim();
        if query.chars().count() < 3 || query.chars().count() > 120 {
            return Vec::new();
        }
        let Ok(mut url) = reqwest::Url::parse(&format!("{}/api/suggest", self.origin)) else {
            return Vec::new();
        };
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("q", query);
            if let Some(n) = near.filter(|n| n.lat.is_finite() && n.lng.is_finite()) {
                pairs.append_pair("near", &format!("{:.5},{:.5}", n.lat, n.lng));
            }
        }
        let response = self.client.get(url).timeout(TIMEOUT).send().await;
        match response {
            Ok(r) if r.status().is_success() => self
                .json(r)
                .await
                .map(|v| parse_suggestions(&v))
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Plano de rota calculado pelo servidor (tempos com trânsito do Google ou da TomTom e o
    /// traçado pelas ruas), inclusive quando há "Chegar até" numa parada específica.
    pub async fn plan(&self, request: &PlanRequest) -> Result<PlanResponse, SitePlanError> {
        let response = self
            .client
            .post(format!("{}/api/plan", self.origin))
            .timeout(PLAN_TIMEOUT)
            .json(&plan_body(request))
            .send()
            .await
            .map_err(|_| SitePlanError::Unavailable)?;
        let status = response.status();
        if status.as_u16() == 422 {
            return Err(SitePlanError::NoRoute(NoRoute { from: None, to: None }));
        }
        if !status.is_success() {
            return Err(SitePlanError::Unavailable);
        }
        let value = self.json(response).await.ok_or(SitePlanError::Unavailable)?;
        let site: SitePlan = serde_json::from_value(value).map_err(|_| SitePlanError::Unavailable)?;
        plan_from_site(site, request).ok_or(SitePlanError::Unavailable)
    }

    /// Comentário da IA sobre a ordem, pelo servidor (as chaves da IA ficam lá).
    pub async fn ai_review(&self, input: &ReviewInput) -> Option<(AiTier, ReviewResult)> {
        if input.labels.len() < 3
            || input.labels.len() > 22
            || input.leg_minutes.len() + 1 != input.labels.len()
        {
            return None;
        }
        let body = serde_json::json!({
            "labels": input.labels.iter().map(|l| l.chars().take(120).collect::<String>()).collect::<Vec<_>>(),
            "legMinutes": input.leg_minutes.iter().map(|m| (*m).clamp(0, 100_000)).collect::<Vec<_>>(),
            "roundTrip": input.round_trip,
            "lockedCount": input.locked_count.min(20),
            "stopCount": input.stop_count.map(|n| n.min(20)),
            "exact": input.exact,
        });
        let value = self.post_json("/api/ai/review", &body).await?;
        let tier: AiTier = serde_json::from_value(value.get("tier")?.clone()).ok()?;
        let review: ReviewResult = serde_json::from_value(value.get("review")?.clone()).ok()?;
        (tier != AiTier::Local).then_some((tier, review))
    }

    /// Frase livre → lista de buscas de lugares, pelo servidor.
    pub async fn ai_parse(&self, text: &str) -> Option<(AiTier, Vec<String>)> {
        let text = text.trim();
        if text.chars().count() < 3 || text.chars().count() > 600 {
            return None;
        }
        let value = self
            .post_json("/api/ai/parse", &serde_json::json!({ "text": text }))
            .await?;
        let tier: AiTier = serde_json::from_value(value.get("tier")?.clone()).ok()?;
        let places: Vec<String> = value
            .get("places")?
            .as_array()?
            .iter()
            .filter_map(|p| p.as_str().map(|s| s.chars().take(200).collect()))
            .take(10)
            .collect();
        (tier != AiTier::Local && !places.is_empty()).then_some((tier, places))
    }

    async fn post_json(&self, path: &str, body: &Value) -> Option<Value> {
        let response = self
            .client
            .post(format!("{}{path}", self.origin))
            .timeout(AI_TIMEOUT)
            .json(body)
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        self.json(response).await
    }

    /// O servidor tem o envio de estatísticas ligado?
    pub async fn report_available(&self) -> bool {
        let response = self
            .client
            .get(format!("{}/api/status", self.origin))
            .timeout(TIMEOUT)
            .send()
            .await;
        match response {
            Ok(r) if r.status().is_success() => self
                .json(r)
                .await
                .and_then(|v| v.get("tripReport").and_then(Value::as_bool))
                .unwrap_or(false),
            _ => false,
        }
    }

    /// Envia o relatório anônimo (o corpo `{ report, copyTo }` já montado e validado).
    pub async fn send_report(&self, report: &Value, copy_to: Option<&str>) -> ReportOutcome {
        let copy_to = match copy_to.map(str::trim).filter(|c| !c.is_empty()) {
            Some(c) if is_plausible_email(c) => Some(c.to_owned()),
            Some(_) => return ReportOutcome::Failed,
            None => None,
        };
        let body = serde_json::json!({ "report": report, "copyTo": copy_to });
        let response = self
            .client
            .post(format!("{}/api/trip-report", self.origin))
            .timeout(TIMEOUT)
            .json(&body)
            .send()
            .await;
        match response {
            Ok(r) => outcome_of_status(r.status().as_u16()),
            Err(_) => ReportOutcome::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_sugestoes_validas_e_ignora_as_quebradas() {
        let body = json!({ "suggestions": [
            { "label": "Rua Augusta", "detail": "Lisboa", "lat": 38.71, "lng": -9.13 },
            { "label": "", "detail": "x", "lat": 38.7, "lng": -9.1 },
            { "label": "Fora do mundo", "detail": "", "lat": 99.0, "lng": 0.0 },
            { "label": "Sem coordenada", "detail": "" },
            { "label": "Sem detalhe", "lat": 41.15, "lng": -8.61 }
        ]});
        let s = parse_suggestions(&body);
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].label, "Rua Augusta");
        assert_eq!(s[1].detail, "");
        assert!(parse_suggestions(&json!({})).is_empty());
        assert!(parse_suggestions(&json!({ "suggestions": "x" })).is_empty());
    }

    #[test]
    fn limita_a_quantidade_e_o_tamanho_dos_textos() {
        let many: Vec<Value> = (0..30)
            .map(|i| json!({ "label": "x".repeat(500), "detail": "y".repeat(500), "lat": 1.0, "lng": f64::from(i) }))
            .collect();
        let s = parse_suggestions(&json!({ "suggestions": many }));
        assert_eq!(s.len(), MAX_SUGGESTIONS);
        assert!(s[0].label.len() <= 160 && s[0].detail.len() <= 200);
    }

    fn request(stops: &[&str], round_trip: bool, mode: TimeMode, break_seconds: f64) -> PlanRequest {
        let point = |id: &str| PlanPoint {
            id: id.into(),
            lat: 38.7,
            lng: -9.1,
            dwell_min: Some(10.4),
        };
        PlanRequest {
            start: point("A"),
            stops: stops.iter().map(|s| point(s)).collect(),
            end: None,
            round_trip,
            locks: Default::default(),
            mode,
            at_ms: Some(1_700_000_000_000),
            heading: Some(-90.0),
            break_seconds,
            break_legs: Default::default(),
            arrive_stop: None,
            avoid_tolls: false,
        }
    }

    fn site_json() -> Value {
        json!({
            "order": ["S2", "S1"], "legSeconds": [600.0, 300.0, 900.0], "totalSeconds": 1800.0,
            "dwellSeconds": 1200.0, "typedSeconds": 2000.0, "bestSeconds": 1800.0, "exact": true,
            "lockedCount": 0, "departAt": "2023-11-14T22:13:20.000Z", "arriveAt": "2023-11-14T23:03:20.000Z",
            "source": { "name": "google", "label": "Google com trânsito", "trafficAware": true, "estimated": false },
            "streetLegs": [
                { "coordinates": [[-9.1, 38.7], [-9.2, 38.8]], "seconds": 600.0, "meters": 5000.0 },
                { "coordinates": [[-9.2, 38.8], [-9.3, 38.9]], "seconds": 300.0, "meters": 2000.0 },
                { "coordinates": [[-9.3, 38.9], [-9.1, 38.7]], "seconds": 900.0, "meters": 8000.0 }
            ],
            "streetSource": "Google", "checkedSeconds": 1790.0, "arrival": null, "deadline": null
        })
    }

    #[test]
    fn corpo_do_plano_leva_so_ids_coordenadas_e_o_que_o_servidor_pede() {
        let body = plan_body(&request(&["S1", "S2"], true, TimeMode::Depart, 0.0));
        assert_eq!(body["roundTrip"], true);
        assert!(body["end"].is_null());
        assert_eq!(body["mode"], "depart");
        assert_eq!(body["at"], "2023-11-14T22:13:20.000Z");
        assert_eq!(body["heading"], 270.0); // -90 vira 270
        assert_eq!(body["stops"][0]["dwellMin"], 10);
        assert!(body["start"].get("dwellMin").is_none());
        assert!(body.get("avoidTolls").is_none()); // só vai quando ligado
        let mut with_tolls = request(&["S1"], true, TimeMode::Depart, 0.0);
        with_tolls.avoid_tolls = true;
        assert_eq!(plan_body(&with_tolls)["avoidTolls"], true);
        let keys: Vec<&str> = body["stops"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert!(
            keys.iter().all(|k| ["id", "lat", "lng", "dwellMin"].contains(k)),
            "{keys:?}"
        );
    }

    #[test]
    fn plano_do_site_vira_plano_do_app_com_as_pausas_somadas() {
        let site: SitePlan = serde_json::from_value(site_json()).unwrap();
        // Saindo agora: a chegada ganha os 15 min de pausa.
        let plan = plan_from_site(site, &request(&["S1", "S2"], true, TimeMode::Depart, 900.0)).unwrap();
        assert_eq!(plan.order, ["S2", "S1"]);
        assert_eq!(plan.depart_at_ms, 1_700_000_000_000);
        assert_eq!(plan.arrive_at_ms, 1_700_003_000_000 + 900_000);
        assert_eq!(plan.break_seconds, 900.0);
        assert!(plan.source.traffic_aware && !plan.source.estimated);
        assert_eq!(plan.street_legs.as_ref().map(Vec::len), Some(3));
        // Chegando até: a chegada fica, a saída recua.
        let site: SitePlan = serde_json::from_value(site_json()).unwrap();
        let plan = plan_from_site(site, &request(&["S1", "S2"], true, TimeMode::Arrive, 900.0)).unwrap();
        assert_eq!(plan.arrive_at_ms, 1_700_003_000_000);
        assert_eq!(plan.depart_at_ms, 1_700_000_000_000 - 900_000);
    }

    #[test]
    fn chegar_ate_numa_parada_mantem_tracado_e_ancora_horario_nela() {
        // site_json devolve order = ["S2", "S1"], legSeconds = [600, 300, 900], totalSeconds = 1800, dwellSeconds = 1200.
        let mut req = request(&["S1", "S2"], true, TimeMode::Arrive, 900.0);
        req.at_ms = Some(1_700_010_000_000);
        req.break_legs.insert(0, 300.0);
        req.break_legs.insert(1, 600.0);
        // Chegar em S1 (segunda parada visitada, índice 1): conta trecho 0 (600s + 300s pausa),
        // permanência em S2 (10 min = 600s) e trecho 1 (300s + 600s pausa) = 2400s antes de 1_700_010_000_000.
        req.arrive_stop = Some("S1".into());
        let site: SitePlan = serde_json::from_value(site_json()).unwrap();
        let plan = plan_from_site(site, &req).unwrap();
        assert_eq!(plan.street_legs.as_ref().map(Vec::len), Some(3));
        assert_eq!(plan.depart_at_ms, 1_700_010_000_000 - 2_400_000);
        // Total da rota: 1800s direção + 1200s permanências + 900s pausas = 3900s.
        assert_eq!(plan.arrive_at_ms, plan.depart_at_ms + 3_900_000);
    }

    #[test]
    fn plano_do_site_que_nao_bate_com_o_pedido_e_recusado() {
        let mk = || serde_json::from_value::<SitePlan>(site_json()).unwrap();
        // Trechos a menos que o pedido (sem a volta ao início).
        assert!(plan_from_site(mk(), &request(&["S1", "S2"], false, TimeMode::Depart, 0.0)).is_none());
        // Paradas diferentes das do pedido.
        assert!(plan_from_site(mk(), &request(&["S1"], true, TimeMode::Depart, 0.0)).is_none());
        // Tempo que não é número.
        let mut bad = mk();
        bad.leg_seconds[0] = f64::NAN;
        assert!(plan_from_site(bad, &request(&["S1", "S2"], true, TimeMode::Depart, 0.0)).is_none());
        // Data ilegível.
        let mut bad = mk();
        bad.arrive_at = "ontem".into();
        assert!(plan_from_site(bad, &request(&["S1", "S2"], true, TimeMode::Depart, 0.0)).is_none());
    }

    #[test]
    fn codigos_do_servidor_viram_resultados() {
        assert_eq!(outcome_of_status(202), ReportOutcome::Sent);
        assert_eq!(outcome_of_status(503), ReportOutcome::Unavailable);
        assert_eq!(outcome_of_status(429), ReportOutcome::TooMany);
        assert_eq!(outcome_of_status(422), ReportOutcome::Trivial);
        assert_eq!(outcome_of_status(400), ReportOutcome::Failed);
        assert_eq!(outcome_of_status(500), ReportOutcome::Failed);
    }

    #[test]
    fn confere_o_formato_do_email() {
        assert!(is_plausible_email("pessoa@exemplo.com"));
        assert!(is_plausible_email("  a.b+c@d.pt "));
        for bad in [
            "",
            "sem-arroba",
            "a@b",
            "a@@b.com",
            "@b.com",
            "a@.com",
            "a@b.",
            "a b@c.com",
            "a@b.com\nBcc: x@y.z",
        ] {
            assert!(!is_plausible_email(bad), "{bad:?}");
        }
        assert!(!is_plausible_email(&format!("{}@b.com", "a".repeat(260))));
    }

    #[tokio::test]
    async fn pedido_invalido_nao_sai_do_aparelho() {
        // Origem que nunca responde: se algo saísse, o teste demoraria ou daria erro de rede.
        let api = SiteApi::with_origin(reqwest::Client::new(), "http://127.0.0.1:9");
        assert!(api.suggest("ab", None).await.is_empty()); // curto demais
        assert!(api.suggest(&"x".repeat(200), None).await.is_empty()); // longo demais
        assert_eq!(
            api.send_report(&json!({}), Some("nao-e-email")).await,
            ReportOutcome::Failed
        );
        assert_eq!(api.send_report(&json!({}), None).await, ReportOutcome::Failed); // sem servidor
        // Sem servidor, tanto "Sair em" quanto "Chegar até" numa parada caem no cálculo local.
        let mut req = request(&["S1"], true, TimeMode::Arrive, 0.0);
        req.arrive_stop = Some("S1".into());
        assert_eq!(api.plan(&req).await, Err(SitePlanError::Unavailable));
        // Sem servidor, o plano pede o cálculo local.
        assert_eq!(
            api.plan(&request(&["S1"], true, TimeMode::Depart, 0.0)).await,
            Err(SitePlanError::Unavailable)
        );
        assert!(api
            .ai_review(&ReviewInput {
                labels: vec!["a".into()],
                leg_minutes: vec![],
                round_trip: true,
                locked_count: 0,
                stop_count: None,
                exact: true,
                language: String::new()
            })
            .await
            .is_none());
        assert!(api.ai_parse("ab").await.is_none());
    }
}
