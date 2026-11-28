//! Geometria da rota final, trecho a trecho, para desenhar a linha pelas ruas e
//! conferir tempo e distância. Port de `src/lib/server/route-geometry.ts`.
//!
//! - TomTom Calculate Route:
//!   `GET https://api.tomtom.com/routing/1/calculateRoute/{lat,lon:lat,lon…}/json`
//! - O servidor demo do OSRM, que o site usa só em desenvolvimento, não foi
//!   portado: a política dele não permite uso em produção.

use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cache::{Cache, CacheExt};
use crate::coords::LatLng;
use crate::geo::{haversine_meters, js_round};
use crate::matrix::is_near_now;
use crate::resilience::{with_policy, Attempt, CallError, CircuitBreaker, Policy};
use crate::route_progress::{angle_delta, bearing_deg, distance_m};
use crate::solver::time_slot;
use crate::timefmt::{iso_utc, utc_weekday};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteLeg {
    /// Linha do trecho em `[lng, lat]`.
    pub coordinates: Vec<[f64; 2]>,
    pub seconds: f64,
    pub meters: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteGeometry {
    /// Um item por trecho (início → parada 1, parada 1 → parada 2, …).
    pub legs: Vec<RouteLeg>,
    /// Tempo total conferido pela rota real.
    pub seconds: f64,
    pub meters: f64,
    /// Nome do provedor, mostrado ao clicar na linha.
    pub source: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GeometryOutcome {
    Route(RouteGeometry),
    /// O provedor afirma que não existe caminho de carro.
    NoRoute,
    /// Sem provedor ou o provedor falhou: o mapa fica só com as retas.
    Unavailable,
}

#[async_trait]
pub trait GeometryService: Send + Sync {
    /// `heading`: direção em que o carro anda no primeiro ponto (graus a partir
    /// do norte, sentido horário). Na viagem, faz a rota recalculada sair no
    /// sentido em que o carro já está, em vez de mandar dar meia-volta.
    async fn get_route(&self, points: &[LatLng], depart_at_ms: i64, heading: Option<f64>) -> GeometryOutcome;
}

/// Sem serviço de traçado.
pub struct NoGeometry;

#[async_trait]
impl GeometryService for NoGeometry {
    async fn get_route(&self, _: &[LatLng], _: i64, _: Option<f64>) -> GeometryOutcome {
        GeometryOutcome::Unavailable
    }
}

/// Tenta cada serviço em ordem e fica com o primeiro que responder.
pub struct ChainGeometry(pub Vec<Arc<dyn GeometryService>>);

#[async_trait]
impl GeometryService for ChainGeometry {
    async fn get_route(&self, points: &[LatLng], depart_at_ms: i64, heading: Option<f64>) -> GeometryOutcome {
        for service in &self.0 {
            match service.get_route(points, depart_at_ms, heading).await {
                GeometryOutcome::Unavailable => {}
                answer => return answer,
            }
        }
        GeometryOutcome::Unavailable
    }
}

/// O Calculate Route aceita no máximo 150 pontos intermediários.
const MAX_POINTS: usize = 150;

fn total(legs: Vec<RouteLeg>, source: &str) -> RouteGeometry {
    let legs: Vec<RouteLeg> = legs
        .into_iter()
        .map(|mut leg| {
            leg.coordinates = smooth_line(&leg.coordinates);
            leg
        })
        .collect();
    RouteGeometry {
        seconds: legs.iter().map(|l| l.seconds).sum(),
        meters: legs.iter().map(|l| l.meters).sum(),
        legs,
        source: source.to_owned(),
    }
}

/// Suaviza quinas secas em curvas e rotundas sem tirar a linha do leito da via:
/// aplica um arco quadrático de Bézier limitado a no máximo 14 m (e 35% do menor
/// segmento vizinho) em cada vértice interno com mudança de direção entre 6° e 165°.
pub fn smooth_line(coords: &[[f64; 2]]) -> Vec<[f64; 2]> {
    if coords.len() < 3 || coords.len() > 6_000 {
        return coords.to_vec();
    }
    let mut pts: Vec<[f64; 2]> = Vec::with_capacity(coords.len());
    for &p in coords {
        if pts.last().is_none_or(|&last| distance_m(last, p) >= 0.3) {
            pts.push(p);
        }
    }
    if let Some(&last_orig) = coords.last() {
        if pts.last() != Some(&last_orig) {
            pts.push(last_orig);
        }
    }
    if pts.len() < 3 {
        return coords.to_vec();
    }

    let lerp = |a: [f64; 2], b: [f64; 2], t: f64| -> [f64; 2] {
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    };
    let bezier = |a: [f64; 2], ctrl: [f64; 2], b: [f64; 2], s: f64| -> [f64; 2] {
        let u = 1.0 - s;
        [
            u * u * a[0] + 2.0 * u * s * ctrl[0] + s * s * b[0],
            u * u * a[1] + 2.0 * u * s * ctrl[1] + s * s * b[1],
        ]
    };

    let mut out: Vec<[f64; 2]> = Vec::with_capacity(pts.len() * 2);
    out.push(pts[0]);
    for i in 1..pts.len() - 1 {
        let (p0, p1, p2) = (pts[i - 1], pts[i], pts[i + 1]);
        let d1 = distance_m(p0, p1);
        let d2 = distance_m(p1, p2);
        let turn = angle_delta(bearing_deg(p0, p1), bearing_deg(p1, p2)).abs();
        if d1 < 1.5 || d2 < 1.5 || !(6.0..=165.0).contains(&turn) {
            out.push(p1);
            continue;
        }
        let r = (d1.min(d2) * 0.35).min(14.0);
        let a = lerp(p0, p1, (1.0 - r / d1).clamp(0.0, 1.0));
        let b = lerp(p1, p2, (r / d2).clamp(0.0, 1.0));
        let steps: usize = if turn >= 25.0 { 4 } else { 2 };
        for step in 0..=steps {
            let s = step as f64 / steps as f64;
            let pt = bezier(a, p1, b, s);
            if out.last().is_none_or(|&prev| distance_m(prev, pt) >= 0.15) {
                out.push(pt);
            }
        }
    }
    if let Some(&end) = pts.last() {
        if out.last().is_none_or(|&prev| prev != end) {
            out.push(end);
        }
    }
    out
}

/// A TomTom diz que não há caminho: responde HTTP 400 com code `NO_ROUTE_FOUND`.
pub fn is_tomtom_no_route(body: &Value) -> bool {
    let codes = [
        body.pointer("/detailedError/code"),
        body.pointer("/error/code"),
        body.get("code"),
    ];
    codes
        .iter()
        .flatten()
        .any(|c| c.as_str() == Some("NO_ROUTE_FOUND"))
}

/// Direção arredondada a 10° (inteiro de 0 a 359), para o cache servir.
pub fn round_heading(heading: f64) -> u32 {
    let wrapped = heading.rem_euclid(360.0);
    ((wrapped / 10.0).round() as u32 * 10) % 360
}

/// Endereço do Calculate Route, sem a chave (a chave entra em [`tomtom_route_url`]).
pub fn tomtom_route_path(points: &[LatLng]) -> String {
    points
        .iter()
        .map(|p| format!("{:.6},{:.6}", p.lat, p.lng))
        .collect::<Vec<_>>()
        .join(":")
}

pub fn tomtom_route_url(
    api_key: &str,
    points: &[LatLng],
    depart_at_ms: i64,
    now_ms: i64,
    heading: Option<u32>,
) -> String {
    let path = tomtom_route_path(points);
    let mut url = format!(
        "https://api.tomtom.com/routing/1/calculateRoute/{path}/json?key={api_key}\
         &traffic=true&travelMode=car&routeType=fastest&routeRepresentation=polyline\
         &avoid=ferries&sectionType=ferry"
    );
    // Sem departAt o padrão é "now"; datas precisam estar no futuro.
    if depart_at_ms - now_ms >= 60_000 {
        url.push_str(&format!(
            "&departAt={}",
            iso_utc(depart_at_ms).replace(':', "%3A")
        ));
    }
    if let Some(h) = heading {
        url.push_str(&format!("&vehicleHeading={h}"));
    }
    url
}

#[derive(Debug, PartialEq)]
pub enum Interpreted {
    NoRoute,
    Route(RouteGeometry),
    /// Resposta que não serve (trechos faltando, linha curta, números inválidos).
    Invalid,
}

/// Resposta do Calculate Route → rota ou "sem caminho". O avoid da TomTom é só
/// preferência: sem alternativa, ela usa a balsa assim mesmo. Pedir as seções
/// de balsa deixa recusar esses trechos aqui.
pub fn interpret_calculate_route(body: &Value, point_count: usize) -> Interpreted {
    if is_tomtom_no_route(body) {
        return Interpreted::NoRoute;
    }
    let route = body.pointer("/routes/0");
    let has_ferry = route
        .and_then(|r| r.get("sections"))
        .and_then(Value::as_array)
        .is_some_and(|s| {
            s.iter().any(|x| {
                x.get("sectionType")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.eq_ignore_ascii_case("FERRY"))
            })
        });
    if has_ferry {
        return Interpreted::NoRoute;
    }
    let legs: Vec<RouteLeg> = route
        .and_then(|r| r.get("legs"))
        .and_then(Value::as_array)
        .map(|legs| {
            legs.iter()
                .map(|leg| RouteLeg {
                    coordinates: leg
                        .get("points")
                        .and_then(Value::as_array)
                        .map(|pts| {
                            pts.iter()
                                .filter_map(|p| {
                                    Some([p.get("longitude")?.as_f64()?, p.get("latitude")?.as_f64()?])
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    seconds: leg
                        .pointer("/summary/travelTimeInSeconds")
                        .and_then(Value::as_f64)
                        .unwrap_or(f64::NAN),
                    meters: leg
                        .pointer("/summary/lengthInMeters")
                        .and_then(Value::as_f64)
                        .unwrap_or(f64::NAN),
                })
                .collect()
        })
        .unwrap_or_default();
    let valid = legs.len() + 1 == point_count
        && legs
            .iter()
            .all(|l| l.coordinates.len() >= 2 && l.seconds.is_finite() && l.meters.is_finite());
    if valid {
        Interpreted::Route(total(legs, "TomTom"))
    } else {
        Interpreted::Invalid
    }
}

pub struct TomTomGeometry {
    api_key: String,
    client: reqwest::Client,
    cache: Arc<dyn Cache>,
    breaker: CircuitBreaker,
    policy: Policy,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl TomTomGeometry {
    pub fn new(api_key: impl Into<String>, client: reqwest::Client, cache: Arc<dyn Cache>) -> Self {
        Self {
            api_key: api_key.into(),
            client,
            cache,
            breaker: CircuitBreaker::new("tomtom-rota"),
            policy: Policy::default(),
            now: Box::new(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64)
            }),
        }
    }

    async fn fetch(&self, url: &str) -> Result<Value, Attempt<()>> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| Attempt::Failed(e.without_url().to_string()))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| Attempt::Failed(e.without_url().to_string()))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        // "Não há rota" é resposta definitiva: devolve sem contar como falha do serviço.
        match body {
            Some(b) if is_tomtom_no_route(&b) => Ok(b),
            Some(b) if status.is_success() => Ok(b),
            _ => Err(Attempt::Failed(format!("HTTP {}", status.as_u16()))),
        }
    }
}

#[async_trait]
impl GeometryService for TomTomGeometry {
    async fn get_route(&self, points: &[LatLng], depart_at_ms: i64, heading: Option<f64>) -> GeometryOutcome {
        if points.len() < 2 || points.len() > MAX_POINTS {
            return GeometryOutcome::Unavailable;
        }
        let now = (self.now)();
        let heading = heading.map(round_heading);
        let live = is_near_now(depart_at_ms, now);
        let slot = if live {
            format!("live:{}", time_slot(depart_at_ms))
        } else {
            format!(
                "{}:{}",
                utc_weekday(depart_at_ms),
                time_slot(depart_at_ms).rem_euclid(96)
            )
        };
        let heading_key = heading.map_or(String::new(), |h| format!("h{h}:"));
        let key = format!("rt:v2:{slot}:{heading_key}{}", tomtom_route_path(points));
        if let Some(cached) = self.cache.get::<RouteGeometry>(&key) {
            return GeometryOutcome::Route(cached);
        }

        let url = tomtom_route_url(&self.api_key, points, depart_at_ms, now, heading);
        let body = match with_policy(&self.breaker, self.policy, || self.fetch(&url)).await {
            Ok(body) => body,
            Err(CallError::Definitive(())) | Err(CallError::Failed(_)) | Err(CallError::CircuitOpen(_)) => {
                return GeometryOutcome::Unavailable;
            }
        };
        match interpret_calculate_route(&body, points.len()) {
            Interpreted::NoRoute => GeometryOutcome::NoRoute,
            Interpreted::Invalid => GeometryOutcome::Unavailable,
            Interpreted::Route(geometry) => {
                let ttl = if live { 15 * 60 } else { 7 * 24 * 3600 };
                self.cache
                    .set(&key, &geometry, std::time::Duration::from_secs(ttl));
                GeometryOutcome::Route(geometry)
            }
        }
    }
}

// ---------- OSRM de demonstração (só em desenvolvimento) ----------

/// Corta a linha inteira nos pontos mais próximos de cada parada, em sequência.
pub fn split_line(line: &[[f64; 2]], waypoints: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let at = |p: [f64; 2]| LatLng::new(p[1], p[0]);
    let mut cuts = vec![0usize];
    let mut from = 0usize;
    for waypoint in waypoints.iter().take(waypoints.len().saturating_sub(1)).skip(1) {
        let mut best = from;
        let mut best_distance = f64::INFINITY;
        for (i, p) in line.iter().enumerate().skip(from) {
            let d = haversine_meters(at(*p), at(*waypoint));
            if d < best_distance {
                best_distance = d;
                best = i;
            }
        }
        cuts.push(best);
        from = best;
    }
    cuts.push(line.len().saturating_sub(1));
    cuts.windows(2).map(|w| line[w[0]..=w[1]].to_vec()).collect()
}

/// Distância máxima aceitável entre o ponto pedido e a estrada mais próxima.
const MAX_SNAP_METERS: f64 = 5000.0;

/// Resposta do OSRM → rota ou "sem caminho". O servidor demo não aceita
/// `exclude=ferry`, então aqui as balsas ainda entram.
pub fn interpret_osrm(body: &Value, points: &[LatLng]) -> Interpreted {
    if body.get("code").and_then(Value::as_str) == Some("NoRoute") {
        return Interpreted::NoRoute;
    }
    // Ponto sem estrada por perto (no meio do mar, fora da área coberta): o OSRM
    // "encaixa" o ponto na estrada mais próxima, mesmo a milhares de km.
    let waypoints = body.get("waypoints").and_then(Value::as_array);
    if waypoints.is_some_and(|w| {
        w.iter()
            .any(|x| x.get("distance").and_then(Value::as_f64).unwrap_or(0.0) > MAX_SNAP_METERS)
    }) {
        return Interpreted::NoRoute;
    }
    let route = body.pointer("/routes/0");
    let pair = |v: &Value| Some([v.get(0)?.as_f64()?, v.get(1)?.as_f64()?]);
    let line: Vec<[f64; 2]> = route
        .and_then(|r| r.pointer("/geometry/coordinates"))
        .and_then(Value::as_array)
        .map(|c| c.iter().filter_map(pair).collect())
        .unwrap_or_default();
    let summaries = route
        .and_then(|r| r.get("legs"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if body.get("code").and_then(Value::as_str) != Some("Ok")
        || line.len() < 2
        || summaries.len() + 1 != points.len()
    {
        return Interpreted::Invalid;
    }
    let snapped: Vec<[f64; 2]> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            waypoints
                .and_then(|w| w.get(i))
                .and_then(|w| w.get("location"))
                .and_then(pair)
                .unwrap_or([p.lng, p.lat])
        })
        .collect();
    let pieces = split_line(&line, &snapped);
    let legs = summaries
        .iter()
        .enumerate()
        .map(|(i, leg)| RouteLeg {
            coordinates: if pieces[i].len() >= 2 {
                pieces[i].clone()
            } else {
                vec![snapped[i], snapped[i + 1]]
            },
            seconds: js_round(leg.get("duration").and_then(Value::as_f64).unwrap_or(0.0)),
            meters: js_round(leg.get("distance").and_then(Value::as_f64).unwrap_or(0.0)),
        })
        .collect();
    Interpreted::Route(total(legs, "OSRM (demonstração, sem trânsito)"))
}

/// OSRM demo (`router.project-osrm.org`). Sem trânsito. A política dele não
/// permite uso em produção: o app só o liga em builds de desenvolvimento.
pub struct OsrmDemoGeometry {
    client: reqwest::Client,
    cache: Arc<dyn Cache>,
    breaker: CircuitBreaker,
    policy: Policy,
}

impl OsrmDemoGeometry {
    pub fn new(client: reqwest::Client, cache: Arc<dyn Cache>) -> Self {
        Self {
            client,
            cache,
            breaker: CircuitBreaker::new("osrm-demo"),
            policy: Policy::default(),
        }
    }

    async fn fetch(&self, url: &str) -> Result<Value, Attempt<()>> {
        let response = self
            .client
            .get(url)
            .send()
            .await
            .map_err(|e| Attempt::Failed(e.without_url().to_string()))?;
        let status = response.status();
        let body: Option<Value> = response.json().await.ok();
        match body {
            Some(b) if b.get("code").and_then(Value::as_str) == Some("NoRoute") => Ok(b),
            Some(b) if status.is_success() => Ok(b),
            _ => Err(Attempt::Failed(format!("HTTP {}", status.as_u16()))),
        }
    }
}

#[async_trait]
impl GeometryService for OsrmDemoGeometry {
    async fn get_route(
        &self,
        points: &[LatLng],
        _depart_at_ms: i64,
        _heading: Option<f64>,
    ) -> GeometryOutcome {
        if points.len() < 2 || points.len() > 25 {
            return GeometryOutcome::Unavailable;
        }
        let path = points
            .iter()
            .map(|p| format!("{:.6},{:.6}", p.lng, p.lat))
            .collect::<Vec<_>>()
            .join(";");
        let key = format!("rt:v2:osrm:{path}");
        if let Some(cached) = self.cache.get::<RouteGeometry>(&key) {
            return GeometryOutcome::Route(cached);
        }
        let url = format!(
            "https://router.project-osrm.org/route/v1/driving/{path}?overview=full&geometries=geojson&steps=false"
        );
        let Ok(body) = with_policy(&self.breaker, self.policy, || self.fetch(&url)).await else {
            return GeometryOutcome::Unavailable;
        };
        match interpret_osrm(&body, points) {
            Interpreted::NoRoute => GeometryOutcome::NoRoute,
            Interpreted::Invalid => GeometryOutcome::Unavailable,
            Interpreted::Route(geometry) => {
                self.cache
                    .set(&key, &geometry, std::time::Duration::from_secs(24 * 3600));
                GeometryOutcome::Route(geometry)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn leg(seconds: f64, meters: f64) -> Value {
        json!({
            "summary": { "travelTimeInSeconds": seconds, "lengthInMeters": meters },
            "points": [{ "latitude": 38.7, "longitude": -9.1 }, { "latitude": 38.8, "longitude": -9.2 }],
        })
    }

    #[test]
    fn direcao_arredondada_a_10_graus() {
        assert_eq!(round_heading(94.0), 90);
        assert_eq!(round_heading(95.0), 100);
        assert_eq!(round_heading(359.0), 0);
        assert_eq!(round_heading(-10.0), 350);
        assert_eq!(round_heading(725.0), 10); // 725 % 360 = 5 → 0.5 arredonda para cima, como o Math.round do site
    }

    #[test]
    fn endereco_com_balsa_hora_e_direcao() {
        let pts = [LatLng::new(38.7, -9.1), LatLng::new(38.8, -9.2)];
        let url = tomtom_route_url("K", &pts, 0, 0, None);
        assert!(url.starts_with("https://api.tomtom.com/routing/1/calculateRoute/38.700000,-9.100000:38.800000,-9.200000/json?key=K"));
        assert!(url.contains("avoid=ferries") && url.contains("sectionType=ferry"));
        assert!(!url.contains("departAt") && !url.contains("vehicleHeading"));
        let url = tomtom_route_url("K", &pts, 1_700_000_000_123, 0, Some(90));
        assert!(url.contains("departAt=2023-11-14T22%3A13%3A20.123Z"));
        assert!(url.contains("vehicleHeading=90"));
    }

    #[test]
    fn rota_valida_soma_tempo_e_distancia() {
        let body = json!({ "routes": [{ "legs": [leg(600.0, 5000.0), leg(300.0, 2000.0)] }] });
        let Interpreted::Route(g) = interpret_calculate_route(&body, 3) else {
            panic!()
        };
        assert_eq!((g.seconds, g.meters, g.legs.len()), (900.0, 7000.0, 2));
        assert_eq!(g.legs[0].coordinates[0], [-9.1, 38.7]);
        assert_eq!(g.source, "TomTom");
    }

    #[test]
    fn recusa_rota_com_balsa_e_sem_caminho() {
        let ferry =
            json!({ "routes": [{ "legs": [leg(600.0, 5000.0)], "sections": [{ "sectionType": "FERRY" }] }] });
        assert_eq!(interpret_calculate_route(&ferry, 2), Interpreted::NoRoute);
        let car_train = json!({ "routes": [{ "legs": [leg(600.0, 5000.0)], "sections": [{ "sectionType": "CAR_TRAIN" }] }] });
        assert!(matches!(
            interpret_calculate_route(&car_train, 2),
            Interpreted::Route(_)
        ));
        for no in [
            json!({ "detailedError": { "code": "NO_ROUTE_FOUND" } }),
            json!({ "error": { "code": "NO_ROUTE_FOUND" } }),
            json!({ "code": "NO_ROUTE_FOUND" }),
        ] {
            assert!(is_tomtom_no_route(&no));
            assert_eq!(interpret_calculate_route(&no, 2), Interpreted::NoRoute);
        }
        assert!(!is_tomtom_no_route(&json!({ "error": "texto" })));
    }

    #[test]
    fn resposta_incompleta_e_invalida() {
        let few = json!({ "routes": [{ "legs": [leg(600.0, 5000.0)] }] });
        assert_eq!(interpret_calculate_route(&few, 3), Interpreted::Invalid);
        let no_time = json!({ "routes": [{ "legs": [{ "summary": {}, "points": [] }] }] });
        assert_eq!(interpret_calculate_route(&no_time, 2), Interpreted::Invalid);
        assert_eq!(interpret_calculate_route(&json!({}), 2), Interpreted::Invalid);
    }

    struct Fixed(GeometryOutcome);

    #[async_trait]
    impl GeometryService for Fixed {
        async fn get_route(&self, _: &[LatLng], _: i64, _: Option<f64>) -> GeometryOutcome {
            self.0.clone()
        }
    }

    #[tokio::test]
    async fn cadeia_fica_com_o_primeiro_que_responde_inclusive_sem_caminho() {
        let route = GeometryOutcome::Route(total(vec![], "x"));
        let pts = [LatLng::new(0.0, 0.0), LatLng::new(1.0, 1.0)];
        let chain = ChainGeometry(vec![
            Arc::new(Fixed(GeometryOutcome::Unavailable)),
            Arc::new(Fixed(GeometryOutcome::NoRoute)),
            Arc::new(Fixed(route.clone())),
        ]);
        assert_eq!(chain.get_route(&pts, 0, None).await, GeometryOutcome::NoRoute);
        let chain = ChainGeometry(vec![
            Arc::new(Fixed(GeometryOutcome::Unavailable)),
            Arc::new(Fixed(route.clone())),
        ]);
        assert_eq!(chain.get_route(&pts, 0, None).await, route);
        assert_eq!(
            NoGeometry.get_route(&pts, 0, None).await,
            GeometryOutcome::Unavailable
        );
    }

    #[test]
    fn corta_a_linha_do_osrm_nas_paradas() {
        // Uma linha reta para leste com 5 pontos; a parada do meio fica perto do ponto 2.
        let line = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0], [4.0, 0.0]];
        let waypoints = [[0.0, 0.0], [2.01, 0.0], [4.0, 0.0]];
        let pieces = split_line(&line, &waypoints);
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0], vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]);
        assert_eq!(pieces[1], vec![[2.0, 0.0], [3.0, 0.0], [4.0, 0.0]]);
    }

    fn osrm_body() -> Value {
        json!({
            "code": "Ok",
            "routes": [{
                "geometry": { "coordinates": [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [3.0, 0.0], [4.0, 0.0]] },
                "legs": [{ "duration": 600.4, "distance": 5000.6 }, { "duration": 300.0, "distance": 2000.0 }],
            }],
            "waypoints": [
                { "location": [0.0, 0.0], "distance": 5.0 },
                { "location": [2.0, 0.0], "distance": 12.0 },
                { "location": [4.0, 0.0], "distance": 3.0 },
            ],
        })
    }

    #[test]
    fn osrm_resposta_valida_vira_rota_por_trecho() {
        let pts = [
            LatLng::new(0.0, 0.0),
            LatLng::new(0.0, 2.0),
            LatLng::new(0.0, 4.0),
        ];
        let Interpreted::Route(g) = interpret_osrm(&osrm_body(), &pts) else {
            panic!()
        };
        assert_eq!(g.legs.len(), 2);
        assert_eq!((g.legs[0].seconds, g.legs[0].meters), (600.0, 5001.0));
        assert_eq!(g.legs[1].coordinates.first(), Some(&[2.0, 0.0]));
        assert_eq!((g.seconds, g.meters), (900.0, 7001.0));
        assert!(g.source.starts_with("OSRM"));
    }

    #[test]
    fn osrm_sem_caminho_ponto_longe_da_estrada_e_resposta_invalida() {
        let pts = [
            LatLng::new(0.0, 0.0),
            LatLng::new(0.0, 2.0),
            LatLng::new(0.0, 4.0),
        ];
        assert_eq!(
            interpret_osrm(&json!({ "code": "NoRoute" }), &pts),
            Interpreted::NoRoute
        );
        let mut far = osrm_body();
        far["waypoints"][1]["distance"] = json!(9000.0);
        assert_eq!(interpret_osrm(&far, &pts), Interpreted::NoRoute);
        // Pontos a mais do que trechos: não serve.
        let two = [pts[0], pts[1]];
        assert_eq!(interpret_osrm(&osrm_body(), &two), Interpreted::Invalid);
        assert_eq!(
            interpret_osrm(&json!({ "code": "InvalidQuery" }), &pts),
            Interpreted::Invalid
        );
    }

    #[test]
    fn suaviza_esquinas_e_rotundas_sem_sair_da_via_nem_mexer_em_retas() {
        // Reta pura: continua sem pontos extras.
        let straight = [[-9.15, 38.70], [-9.14, 38.70], [-9.13, 38.70]];
        assert_eq!(smooth_line(&straight), straight);

        // Esquina de 90° (100 m leste e 100 m norte): arredonda perto da esquina, mantendo início e fim.
        let corner = [[-9.1500, 38.7000], [-9.1488, 38.7000], [-9.1488, 38.7010]];
        let smoothed = smooth_line(&corner);
        assert!(smoothed.len() > corner.len());
        assert_eq!(smoothed.first(), corner.first());
        assert_eq!(smoothed.last(), corner.last());
        // Todos os pontos novos ficam perto do vértice da esquina (dentro do leito da via, < 15 m).
        for p in &smoothed[1..smoothed.len() - 1] {
            let d_vertex = distance_m(*p, corner[1]);
            assert!(d_vertex <= 15.0, "afastou demais da esquina: {d_vertex}");
        }
        // O vértice seco de 90° deu lugar a giros suaves (< 30° cada passo).
        for w in smoothed.windows(3) {
            let turn = angle_delta(bearing_deg(w[0], w[1]), bearing_deg(w[1], w[2])).abs();
            assert!(turn < 30.0, "giro ainda seco: {turn}");
        }
    }
}
