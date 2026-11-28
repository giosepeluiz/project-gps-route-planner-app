//! Acompanhamento da viagem pelo GPS: qual é o próximo destino, quando a pessoa
//! chegou e quando vale recalcular a rota a partir da posição atual. Tudo puro,
//! para testar sem aparelho. Port de `src/lib/trip.ts` do site.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::coords::LatLng;
use crate::geo::{haversine_meters, js_round};
use crate::locks::Locks;
use crate::plan::Place;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TripStatus {
    Running,
    Paused,
    Arrived,
    Finished,
}

/// Leitura do GPS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fix {
    pub lat: f64,
    pub lng: f64,
    /// Raio de incerteza, em metros.
    pub accuracy: f64,
    /// Momento da leitura (ms desde 1970).
    pub at: i64,
    /// Direção do carro (graus), quando se sabe.
    #[serde(default)]
    pub heading: Option<f64>,
}

impl Fix {
    pub fn new(lat: f64, lng: f64, at: i64, accuracy: f64) -> Self {
        Self {
            lat,
            lng,
            accuracy,
            at,
            heading: None,
        }
    }

    pub fn point(&self) -> LatLng {
        LatLng::new(self.lat, self.lng)
    }
}

/// Distância até o destino que conta como "cheguei".
pub const ARRIVAL_RADIUS_M: f64 = 30.0;
/// Com GPS impreciso, o raio de chegada cresce até este limite.
pub const MAX_ARRIVAL_RADIUS_M: f64 = 60.0;
/// Intervalo mínimo entre dois recálculos da rota (poupa a cota dos serviços).
pub const REPLAN_MIN_MS: i64 = 120_000;
/// Deslocamento mínimo para recalcular depois do intervalo.
pub const REPLAN_MIN_MOVE_M: f64 = 250.0;
/// Deslocamento que força um recálculo mesmo antes do intervalo.
pub const REPLAN_FORCE_MOVE_M: f64 = 3_000.0;

/// Próximo destino da viagem: a primeira parada ainda não concluída; com todas
/// feitas, o ponto final (o próprio início em ida e volta). `None` = nada mais a fazer.
pub fn trip_target<'a>(
    stops: &'a [Place],
    done_ids: &HashSet<String>,
    final_place: Option<&'a Place>,
) -> Option<&'a Place> {
    stops.iter().find(|s| !done_ids.contains(&s.id)).or(final_place)
}

/// `true` quando a leitura do GPS está dentro do raio de chegada do destino.
pub fn has_arrived(fix: &Fix, target: LatLng) -> bool {
    let radius = fix.accuracy.clamp(ARRIVAL_RADIUS_M, MAX_ARRIVAL_RADIUS_M);
    haversine_meters(fix.point(), target) <= radius
}

/// Passou pelo destino sem entrar no raio (GPS ruim, ponto do outro lado da
/// rua): chegou perto (até `PASS_NEAR_M`) e agora já se afasta do ponto mais próximo.
pub const PASS_NEAR_M: f64 = 70.0;
pub const PASS_AWAY_M: f64 = 20.0;

pub fn has_passed(closest_m: f64, now_m: f64) -> bool {
    closest_m <= PASS_NEAR_M && now_m >= closest_m + PASS_AWAY_M
}

/// `true` quando vale recalcular a rota a partir desta leitura.
pub fn should_replan(last: Option<&Fix>, fix: &Fix) -> bool {
    let Some(last) = last else { return true };
    let moved = haversine_meters(last.point(), fix.point());
    if moved >= REPLAN_FORCE_MOVE_M {
        return true;
    }
    fix.at - last.at >= REPLAN_MIN_MS && moved >= REPLAN_MIN_MOVE_M
}

/// Rota que falta, saindo da posição atual: as paradas pendentes na ordem já
/// combinada (todas travadas, para a ordem não mudar no meio da viagem) e o fim.
#[derive(Debug, Clone, PartialEq)]
pub struct RemainingRoute {
    pub start: Place,
    pub stops: Vec<Place>,
    pub end: Option<Place>,
    pub end_same: bool,
    pub locks: Locks,
}

pub fn remaining_route(here: Place, pending: &[Place], final_place: Option<Place>) -> RemainingRoute {
    let locks = pending
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.clone(), i))
        .collect();
    RemainingRoute {
        start: here,
        stops: pending.to_vec(),
        end: final_place,
        end_same: false,
        locks,
    }
}

/// Distância total da rota, em metros. Usa a distância pelas ruas quando o
/// provedor a devolveu; senão estima (linha reta × 1.4) e marca como estimativa.
pub fn route_meters(sequence: &[LatLng], street_leg_meters: Option<&[f64]>) -> (f64, bool) {
    if let Some(legs) = street_leg_meters {
        if legs.len() + 1 == sequence.len() && legs.iter().all(|m| m.is_finite()) {
            return (legs.iter().sum(), false);
        }
    }
    let meters: f64 = sequence
        .windows(2)
        .map(|w| haversine_meters(w[0], w[1]) * 1.4)
        .sum();
    (js_round(meters), true)
}

// ---------- Desvio de rota e direção ----------

/// Raio em que a posição "gruda" na linha da rota (cresce com GPS impreciso).
pub const SNAP_RADIUS_M: f64 = 45.0;
pub const MAX_SNAP_RADIUS_M: f64 = 90.0;
/// Longe da linha mais do que isso, o carro saiu da rota.
pub const OFF_ROUTE_M: f64 = 45.0;
pub const MAX_OFF_ROUTE_M: f64 = 120.0;
/// Leituras seguidas fora da rota antes de recalcular (evita alarme por um salto do GPS).
pub const OFF_ROUTE_FIXES: u32 = 2;
/// Intervalo mínimo entre recálculos por desvio.
pub const REROUTE_MIN_MS: i64 = 12_000;

pub fn snap_radius(accuracy: f64) -> f64 {
    (accuracy * 1.2).clamp(SNAP_RADIUS_M, MAX_SNAP_RADIUS_M)
}

pub fn is_off_route(distance_from_line_m: f64, accuracy: f64) -> bool {
    distance_from_line_m > (accuracy * 1.4).clamp(OFF_ROUTE_M, MAX_OFF_ROUTE_M)
}

/// Recálculo por desvio: logo, mas não mais de um a cada `REROUTE_MIN_MS`.
pub fn should_reroute(last: Option<&Fix>, fix: &Fix, off_route_fixes: u32) -> bool {
    if off_route_fixes < OFF_ROUTE_FIXES {
        return false;
    }
    last.is_none_or(|l| fix.at - l.at >= REROUTE_MIN_MS)
}

/// Direção do carro: a do GPS quando ele está andando (o GPS só sabe a direção
/// em movimento); senão, a do deslocamento desde a leitura anterior; senão, `None`.
pub fn heading_from(
    previous: Option<&Fix>,
    fix: &Fix,
    gps_heading: Option<f64>,
    gps_speed: Option<f64>,
) -> Option<f64> {
    if let Some(h) = gps_heading.filter(|h| h.is_finite()) {
        if gps_speed.unwrap_or(0.0) > 1.5 {
            return Some(h);
        }
    }
    let previous = previous?;
    if haversine_meters(previous.point(), fix.point()) >= 8.0_f64.max(fix.accuracy * 0.5) {
        let rad = std::f64::consts::PI / 180.0;
        let phi1 = previous.lat * rad;
        let phi2 = fix.lat * rad;
        let d_lambda = (fix.lng - previous.lng) * rad;
        let y = d_lambda.sin() * phi2.cos();
        let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * d_lambda.cos();
        return Some((y.atan2(x) / rad + 360.0) % 360.0);
    }
    None
}

// ---------- Estatísticas da viagem ----------

/// O que estava previsto no começo da viagem.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripBaseline {
    pub seconds: f64,
    /// Chegada prevista ao fim (ms).
    pub arrive_at: i64,
    pub meters: f64,
}

/// Diário da viagem, atualizado a cada leitura do GPS.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripLog {
    pub started_at: i64,
    /// Metros percorridos (soma das leituras, sem o tremido do GPS parado).
    pub meters: f64,
    /// Tempo parado (pausas e paradas), em ms.
    pub stopped_ms: i64,
    /// Início da pausa atual, ou `None` se está andando.
    pub stopped_since: Option<i64>,
    /// Última leitura que entrou na soma.
    pub last_counted: Option<Fix>,
}

pub fn new_trip_log(at: i64) -> TripLog {
    TripLog {
        started_at: at,
        meters: 0.0,
        stopped_ms: 0,
        stopped_since: None,
        last_counted: None,
    }
}

/// Soma o deslocamento só quando ele passa da incerteza do GPS (parado, o GPS "anda" sozinho).
pub fn log_fix(log: &TripLog, fix: &Fix) -> TripLog {
    let Some(last) = &log.last_counted else {
        return TripLog {
            last_counted: Some(*fix),
            ..log.clone()
        };
    };
    let moved = haversine_meters(last.point(), fix.point());
    if moved < 10.0_f64.max(fix.accuracy.min(30.0)) {
        return log.clone();
    }
    TripLog {
        meters: log.meters + moved,
        last_counted: Some(*fix),
        ..log.clone()
    }
}

pub fn log_stop(log: &TripLog, at: i64) -> TripLog {
    if log.stopped_since.is_none() {
        TripLog {
            stopped_since: Some(at),
            ..log.clone()
        }
    } else {
        log.clone()
    }
}

pub fn log_go(log: &TripLog, at: i64) -> TripLog {
    let Some(since) = log.stopped_since else {
        return log.clone();
    };
    // Depois de parado, a próxima leitura recomeça a soma (sem contar um "salto").
    TripLog {
        stopped_ms: log.stopped_ms + (at - since),
        stopped_since: None,
        last_counted: None,
        ..log.clone()
    }
}

/// Uma mudança de rota feita pela pessoa no meio da viagem (parada incluída, excluída ou
/// concluída sem chegar). Funciona como um aditivo ao previsto: o tempo e a distância que ela
/// somou (ou tirou) do que faltava.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteChange {
    /// Paradas que entraram na rota.
    pub added: u32,
    /// Paradas que saíram (excluídas ou concluídas sem chegar).
    pub removed: u32,
    /// Diferença no tempo previsto do que faltava (s): positivo soma, negativo tira.
    pub delta_seconds: f64,
    /// Diferença na distância prevista do que faltava (m).
    pub delta_meters: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripSummary {
    pub planned_seconds: Option<f64>,
    pub actual_seconds: f64,
    pub planned_arrive_at: Option<i64>,
    pub arrived_at: i64,
    pub planned_meters: Option<f64>,
    pub actual_meters: f64,
    pub stopped_seconds: f64,
    /// Velocidade média em movimento (km/h), ou `None` se quase não andou.
    pub average_kmh: Option<f64>,
    pub stops_done: u32,
    /// Mudanças de rota feitas durante a viagem, na ordem.
    #[serde(default)]
    pub changes: Vec<RouteChange>,
    /// O previsto já somado das mudanças de rota (igual ao previsto quando não houve nenhuma).
    #[serde(default)]
    pub adjusted_planned_seconds: Option<f64>,
    #[serde(default)]
    pub adjusted_planned_meters: Option<f64>,
    #[serde(default)]
    pub adjusted_planned_arrive_at: Option<i64>,
}

impl TripSummary {
    /// Guarda as mudanças de rota e soma-as ao previsto (nunca abaixo de zero).
    pub fn with_changes(mut self, changes: &[RouteChange]) -> Self {
        let seconds: f64 = changes.iter().map(|c| c.delta_seconds).sum();
        let meters: f64 = changes.iter().map(|c| c.delta_meters).sum();
        self.changes = changes.to_vec();
        self.adjusted_planned_seconds = self.planned_seconds.map(|p| js_round((p + seconds).max(0.0)));
        self.adjusted_planned_meters = self.planned_meters.map(|p| js_round((p + meters).max(0.0)));
        self.adjusted_planned_arrive_at = self
            .planned_arrive_at
            .map(|at| at + (seconds * 1000.0).round() as i64);
        self
    }
}

pub fn summarize_trip(
    log: &TripLog,
    baseline: Option<&TripBaseline>,
    finished_at: i64,
    stops_done: u32,
) -> TripSummary {
    let closed = log_go(log, finished_at);
    let actual_seconds = js_round((finished_at - log.started_at) as f64 / 1000.0).max(0.0);
    let stopped_seconds = js_round(closed.stopped_ms as f64 / 1000.0);
    let moving_seconds = actual_seconds - stopped_seconds;
    TripSummary {
        planned_seconds: baseline.map(|b| b.seconds),
        actual_seconds,
        planned_arrive_at: baseline.map(|b| b.arrive_at),
        arrived_at: finished_at,
        planned_meters: baseline.map(|b| b.meters),
        actual_meters: js_round(closed.meters),
        stopped_seconds,
        average_kmh: (moving_seconds >= 60.0 && closed.meters >= 200.0)
            .then(|| (closed.meters / moving_seconds) * 3.6),
        stops_done,
        changes: Vec::new(),
        adjusted_planned_seconds: baseline.map(|b| b.seconds),
        adjusted_planned_meters: baseline.map(|b| b.meters),
        adjusted_planned_arrive_at: baseline.map(|b| b.arrive_at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: &str, lat: f64, lng: f64) -> Place {
        Place {
            id: id.into(),
            lat,
            lng,
            dwell_minutes: 0.0,
        }
    }

    fn fix(lat: f64, lng: f64, at: i64) -> Fix {
        Fix::new(lat, lng, at, 10.0)
    }

    fn s1() -> Place {
        place("S1", 38.72, -9.15)
    }

    #[test]
    fn o_destino_e_a_primeira_parada_pendente_e_no_fim_o_ponto_final() {
        let (a, s1, s2) = (place("A", 38.7, -9.14), s1(), place("S2", 38.75, -9.2));
        let stops = [s1.clone(), s2];
        let done = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let id = |p: Option<&Place>| p.map(|p| p.id.clone());
        assert_eq!(
            id(trip_target(&stops, &done(&[]), Some(&a))).as_deref(),
            Some("S1")
        );
        assert_eq!(
            id(trip_target(&stops, &done(&["S1"]), Some(&a))).as_deref(),
            Some("S2")
        );
        assert_eq!(
            id(trip_target(&stops, &done(&["S1", "S2"]), Some(&a))).as_deref(),
            Some("A")
        );
        assert_eq!(id(trip_target(&stops, &done(&["S1", "S2"]), None)), None);
    }

    #[test]
    fn mudancas_de_rota_somam_ao_previsto() {
        let log = new_trip_log(0);
        let baseline = TripBaseline {
            seconds: 900.0,
            arrive_at: 900_000,
            meters: 44_200.0,
        };
        let plain = summarize_trip(&log, Some(&baseline), 6_960_000, 2);
        assert_eq!(plain.adjusted_planned_seconds, Some(900.0));
        assert!(plain.changes.is_empty());
        let changes = [
            RouteChange {
                added: 1,
                removed: 0,
                delta_seconds: 2400.0,
                delta_meters: 30_000.0,
            },
            RouteChange {
                added: 0,
                removed: 1,
                delta_seconds: -600.0,
                delta_meters: -5_000.0,
            },
        ];
        let s = plain.with_changes(&changes);
        assert_eq!(s.adjusted_planned_seconds, Some(2700.0));
        assert_eq!(s.adjusted_planned_meters, Some(69_200.0));
        assert_eq!(s.adjusted_planned_arrive_at, Some(900_000 + 1_800_000));
        assert_eq!(s.planned_seconds, Some(900.0)); // o previsto original não muda
                                                    // Sem previsto não há ajustado; e nunca fica negativo.
        let none = summarize_trip(&log, None, 1_000, 0).with_changes(&changes);
        assert_eq!(none.adjusted_planned_seconds, None);
        let tiny = TripBaseline {
            seconds: 100.0,
            arrive_at: 0,
            meters: 100.0,
        };
        let neg = summarize_trip(&log, Some(&tiny), 1_000, 0).with_changes(&changes[1..]);
        assert_eq!(neg.adjusted_planned_seconds, Some(0.0));
    }

    #[test]
    fn chega_so_bem_perto_do_ponto() {
        let target = s1().point();
        assert!(has_arrived(&fix(38.7202, -9.15, 0), target)); // ~22 m
        assert!(!has_arrived(&fix(38.7205, -9.15, 0), target)); // ~55 m com precisão boa
        assert!(has_arrived(&Fix::new(38.7205, -9.15, 0, 60.0), target)); // precisão de 60 m alarga o raio
        assert!(!has_arrived(&fix(38.7015, -9.15, 0), target)); // ~2 km
        assert!(!has_arrived(&Fix::new(38.7225, -9.15, 0, 1000.0), target)); // precisão de 1 km não vira raio de 1 km
    }

    #[test]
    fn passou_pelo_destino() {
        assert!(has_passed(45.0, 70.0));
        assert!(!has_passed(45.0, 55.0));
        assert!(!has_passed(300.0, 400.0));
    }

    #[test]
    fn recalcula_na_primeira_leitura_depois_so_com_tempo_e_deslocamento() {
        let first = fix(38.7, -9.14, 0);
        assert!(should_replan(None, &first));
        assert!(!should_replan(Some(&first), &fix(38.705, -9.14, 60_000))); // cedo demais
        assert!(!should_replan(Some(&first), &fix(38.7001, -9.14, 300_000))); // parado
        assert!(should_replan(Some(&first), &fix(38.705, -9.14, 130_000)));
        assert!(should_replan(Some(&first), &fix(38.74, -9.14, 10_000))); // andou muito
    }

    #[test]
    fn a_rota_que_falta_trava_as_pendentes_na_ordem_atual() {
        let route = remaining_route(
            place("aqui", 38.71, -9.14),
            &[place("S2", 38.75, -9.2), s1()],
            Some(place("A", 38.7, -9.14)),
        );
        assert_eq!(route.locks.get("S2"), Some(&0));
        assert_eq!(route.locks.get("S1"), Some(&1));
        assert_eq!(route.start.id, "aqui");
        assert_eq!(route.end.map(|p| p.id).as_deref(), Some("A"));
        assert!(!route.end_same);
    }

    #[test]
    fn soma_a_distancia_pelas_ruas_ou_estima() {
        let (a, s1) = (LatLng::new(38.7, -9.14), s1().point());
        assert_eq!(
            route_meters(&[a, s1, a], Some(&[3000.0, 3200.0])),
            (6200.0, false)
        );
        let (meters, estimated) = route_meters(&[a, s1], None);
        assert!(estimated && meters > 2000.0);
        // Trechos que não batem com a sequência não valem.
        assert!(route_meters(&[a, s1, s1], Some(&[1.0])).1);
    }

    #[test]
    fn desvio_de_rota() {
        assert_eq!(snap_radius(5.0), 45.0);
        assert_eq!(snap_radius(60.0), 72.0);
        assert_eq!(snap_radius(500.0), 90.0);
        assert!(!is_off_route(40.0, 10.0));
        assert!(is_off_route(55.0, 10.0));
        assert!(!is_off_route(80.0, 70.0)); // GPS de 70 m: tolera até 98 m
        assert!(is_off_route(200.0, 500.0)); // limite de 120 m
    }

    #[test]
    fn recalcula_por_desvio_so_depois_de_2_leituras_e_a_cada_15_s() {
        let last = fix(38.7, -9.14, 0);
        assert!(!should_reroute(Some(&last), &fix(38.7, -9.14, 20_000), 1));
        assert!(should_reroute(Some(&last), &fix(38.7, -9.14, 20_000), 2));
        assert!(!should_reroute(Some(&last), &fix(38.7, -9.14, 10_000), 3));
        assert!(should_reroute(None, &fix(38.7, -9.14, 0), 2));
    }

    #[test]
    fn direcao_do_carro() {
        let a = fix(38.7, -9.14, 0);
        let north = fix(38.7005, -9.14, 1000);
        assert_eq!(
            heading_from(Some(&a), &north, Some(123.0), Some(10.0)),
            Some(123.0)
        );
        assert_eq!(
            heading_from(Some(&a), &north, None, None).map(f64::round),
            Some(0.0)
        );
        assert_eq!(
            heading_from(Some(&a), &fix(38.70001, -9.14, 1000), Some(50.0), Some(0.2)),
            None
        );
        assert_eq!(heading_from(None, &north, None, None), None);
    }

    #[test]
    fn estatisticas_somam_o_caminho_sem_o_tremido_e_descontam_o_parado() {
        let f = |lat, at| Fix::new(lat, -9.14, at, 5.0);
        let mut log = new_trip_log(0);
        log = log_fix(&log, &f(38.7, 0));
        log = log_fix(&log, &f(38.70002, 1000)); // ~2 m: tremido
        assert_eq!(log.meters, 0.0);
        log = log_fix(&log, &f(38.709, 60_000)); // ~1 km
        assert!(log.meters > 990.0);
        log = log_stop(&log, 60_000);
        log = log_go(&log, 360_000); // 5 min parado
                                     // Depois da parada, a primeira leitura só recomeça a soma (sem salto).
        log = log_fix(&log, &f(38.8, 361_000));
        assert!(log.meters < 1010.0);
        let baseline = TripBaseline {
            seconds: 400.0,
            arrive_at: 400_000,
            meters: 1200.0,
        };
        let s = summarize_trip(&log, Some(&baseline), 420_000, 1);
        assert_eq!((s.actual_seconds, s.stopped_seconds), (420.0, 300.0));
        assert!((s.average_kmh.unwrap() - (log.meters / 120.0) * 3.6).abs() < 1e-9);
        assert_eq!((s.planned_meters, s.stops_done), (Some(1200.0), 1));
    }

    #[test]
    fn sem_previsao_os_campos_ficam_vazios() {
        let s = summarize_trip(&new_trip_log(0), None, 30_000, 0);
        assert_eq!(
            (s.planned_seconds, s.planned_arrive_at, s.average_kmh),
            (None, None, None)
        );
    }
}
