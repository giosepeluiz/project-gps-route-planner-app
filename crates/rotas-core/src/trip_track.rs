//! Registro da viagem para as estatísticas anônimas: tempo de cada trecho e de
//! cada parada, pausas, paradas longas sem pausar, recálculos e precisão do GPS.
//! Só números; nenhuma posição sai daqui.
//! Port de `src/lib/trip-track.ts` e do formato de `src/lib/trip-report.ts`.

use serde::{Deserialize, Serialize};

use crate::coords::LatLng;
use crate::geo::{haversine_meters, js_round};
use crate::trip::{Fix, TripSummary};

/// Parado mais que isso no mesmo lugar (sem pausar) conta como "parada longa".
pub const LONG_STILL_MS: i64 = 5 * 60_000;
/// Raio que ainda conta como "o mesmo lugar".
pub const STILL_RADIUS_M: f64 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedLeg {
    pub seconds: f64,
    pub meters: Option<f64>,
    pub dwell_seconds: f64,
    pub rest_break: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackedLeg {
    pub actual_seconds: Option<f64>,
    pub actual_dwell_seconds: Option<f64>,
}

/// Lugar onde o carro está parado agora (sem posição guardada depois da viagem).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Still {
    pub lat: f64,
    pub lng: f64,
    pub since: i64,
    pub last: i64,
    pub counted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripTrack {
    pub leg_started_at: i64,
    pub arrived_at: Option<i64>,
    pub legs: Vec<TrackedLeg>,
    pub pauses: u32,
    pub paused_ms: i64,
    pub pause_since: Option<i64>,
    pub still: Option<Still>,
    pub long_still_count: u32,
    pub long_still_ms: i64,
    pub reroutes: u32,
    pub accuracy_sum: f64,
    pub accuracy_count: u32,
}

pub fn new_track(at: i64) -> TripTrack {
    TripTrack {
        leg_started_at: at,
        arrived_at: None,
        legs: Vec::new(),
        pauses: 0,
        paused_ms: 0,
        pause_since: None,
        still: None,
        long_still_count: 0,
        long_still_ms: 0,
        reroutes: 0,
        accuracy_sum: 0.0,
        accuracy_count: 0,
    }
}

/// Fecha o período parado atual: se passou do limite, soma o tempo.
fn close_still(track: &TripTrack) -> TripTrack {
    let mut next = track.clone();
    if let Some(still) = next.still.take() {
        if still.counted {
            next.long_still_ms += still.last - still.since;
        }
    }
    next
}

pub fn track_fix(track: &TripTrack, fix: &Fix) -> TripTrack {
    let mut next = TripTrack {
        accuracy_sum: track.accuracy_sum + fix.accuracy,
        accuracy_count: track.accuracy_count + 1,
        ..track.clone()
    };
    match next.still {
        Some(still)
            if haversine_meters(LatLng::new(still.lat, still.lng), fix.point())
                <= STILL_RADIUS_M.max(fix.accuracy) =>
        {
            let counted = still.counted || fix.at - still.since >= LONG_STILL_MS;
            next.still = Some(Still {
                last: fix.at,
                counted,
                ..still
            });
            if counted && !still.counted {
                next.long_still_count += 1;
            }
            next
        }
        _ => {
            let mut closed = close_still(&next);
            closed.still = Some(Still {
                lat: fix.lat,
                lng: fix.lng,
                since: fix.at,
                last: fix.at,
                counted: false,
            });
            closed
        }
    }
}

/// Chegou numa parada (ou no fim): fecha o tempo de direção do trecho.
pub fn track_arrive(track: &TripTrack, at: i64) -> TripTrack {
    let mut next = close_still(track);
    next.legs.push(TrackedLeg {
        actual_seconds: Some(js_round((at - track.leg_started_at) as f64 / 1000.0)),
        actual_dwell_seconds: None,
    });
    next.arrived_at = Some(at);
    next
}

/// Saiu da parada: fecha o tempo de permanência e começa o próximo trecho.
pub fn track_leave(track: &TripTrack, at: i64) -> TripTrack {
    let mut next = track.clone();
    let Some(arrived) = track.arrived_at.filter(|_| !track.legs.is_empty()) else {
        next.leg_started_at = at;
        return next;
    };
    if let Some(last) = next.legs.last_mut() {
        last.actual_dwell_seconds = Some(js_round((at - arrived) as f64 / 1000.0));
    }
    next.arrived_at = None;
    next.leg_started_at = at;
    next.still = None;
    next
}

pub fn track_pause(track: &TripTrack, at: i64) -> TripTrack {
    if track.pause_since.is_some() {
        return track.clone();
    }
    TripTrack {
        pauses: track.pauses + 1,
        pause_since: Some(at),
        ..close_still(track)
    }
}

pub fn track_resume(track: &TripTrack, at: i64) -> TripTrack {
    match track.pause_since {
        None => track.clone(),
        Some(since) => TripTrack {
            paused_ms: track.paused_ms + (at - since),
            pause_since: None,
            ..track.clone()
        },
    }
}

pub fn track_reroute(track: &TripTrack) -> TripTrack {
    TripTrack {
        reroutes: track.reroutes + 1,
        ..track.clone()
    }
}

// ---------- Parte "viagem" do relatório anônimo ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripLegReport {
    pub planned_seconds: Option<f64>,
    pub actual_seconds: Option<f64>,
    pub planned_meters: Option<f64>,
    pub planned_dwell_seconds: Option<f64>,
    pub actual_dwell_seconds: Option<f64>,
    /// O trecho teve pausa para descanso planejada.
    pub rest_break: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TripReportTrip {
    pub planned_seconds: Option<f64>,
    pub actual_seconds: f64,
    pub planned_meters: Option<f64>,
    pub actual_meters: f64,
    pub stopped_seconds: f64,
    pub average_kmh: Option<f64>,
    pub stops_planned: u32,
    pub stops_done: u32,
    pub round_trip: bool,
    pub has_end: bool,
    pub pauses_used: u32,
    pub paused_seconds: f64,
    /// Vezes em que ficou mais de 5 min parado no mesmo lugar sem usar o pausar.
    pub long_still_count: u32,
    pub long_still_seconds: f64,
    pub rest_breaks: u32,
    pub rest_break_minutes: u32,
    pub reroutes: u32,
    pub heading_up: bool,
    pub average_gps_accuracy_m: Option<f64>,
    pub legs: Vec<TripLegReport>,
}

/// Escolhas da interface que entram no relatório.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportExtra {
    pub stops_planned: u32,
    pub round_trip: bool,
    pub has_end: bool,
    pub rest_breaks: u32,
    pub rest_break_minutes: u32,
    pub heading_up: bool,
}

pub fn trip_report_of(
    track: &TripTrack,
    summary: &TripSummary,
    planned: &[PlannedLeg],
    extra: &ReportExtra,
    finished_at: i64,
) -> TripReportTrip {
    let closed = track_resume(&close_still(track), finished_at);
    let count = planned.len().max(closed.legs.len());
    let round = |n: f64| js_round(n).max(0.0);
    TripReportTrip {
        // Com mudanças de rota no meio da viagem, o previsto que vale é o ajustado (o servidor
        // só aceita números inteiros).
        planned_seconds: summary.adjusted_planned_seconds.map(round),
        actual_seconds: round(summary.actual_seconds),
        planned_meters: summary.adjusted_planned_meters.map(round),
        actual_meters: round(summary.actual_meters),
        stopped_seconds: round(summary.stopped_seconds),
        average_kmh: summary.average_kmh.map(|k| k.min(400.0)),
        stops_planned: extra.stops_planned,
        stops_done: summary.stops_done,
        round_trip: extra.round_trip,
        has_end: extra.has_end,
        pauses_used: closed.pauses,
        paused_seconds: round(closed.paused_ms as f64 / 1000.0),
        long_still_count: closed.long_still_count,
        long_still_seconds: round(closed.long_still_ms as f64 / 1000.0),
        rest_breaks: extra.rest_breaks,
        rest_break_minutes: extra.rest_break_minutes,
        reroutes: closed.reroutes,
        heading_up: extra.heading_up,
        average_gps_accuracy_m: (closed.accuracy_count > 0)
            .then(|| closed.accuracy_sum / f64::from(closed.accuracy_count)),
        legs: (0..count.min(50))
            .map(|i| TripLegReport {
                planned_seconds: planned.get(i).map(|p| round(p.seconds)),
                actual_seconds: closed.legs.get(i).and_then(|l| l.actual_seconds),
                planned_meters: planned.get(i).and_then(|p| p.meters).map(round),
                planned_dwell_seconds: planned.get(i).map(|p| round(p.dwell_seconds)),
                actual_dwell_seconds: closed.legs.get(i).and_then(|l| l.actual_dwell_seconds),
                rest_break: planned.get(i).is_some_and(|p| p.rest_break),
            })
            .collect(),
    }
}

/// Depois de um envio, novo envio só depois deste tempo.
pub const REPORT_COOLDOWN_MS: i64 = 30 * 60_000;

/// Viagem com números perto de zero (rota curtinha criada só para mandar
/// e-mails): não vale como estatística e não é enviada.
pub fn is_trivial_trip(trip: &TripReportTrip) -> bool {
    trip.actual_meters < 500.0 || trip.actual_seconds < 180.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trip::{new_trip_log, summarize_trip};

    fn fix(lat: f64, at: i64) -> Fix {
        Fix::new(lat, -9.14, at, 10.0)
    }

    #[test]
    fn parada_longa_conta_uma_vez_e_soma_o_tempo() {
        let mut t = new_track(0);
        t = track_fix(&t, &fix(38.7, 0));
        t = track_fix(&t, &fix(38.70001, 120_000)); // ainda no mesmo lugar, 2 min
        assert_eq!(t.long_still_count, 0);
        t = track_fix(&t, &fix(38.70001, LONG_STILL_MS)); // 5 min: passou do limite
        assert_eq!(t.long_still_count, 1);
        t = track_fix(&t, &fix(38.70002, LONG_STILL_MS + 60_000));
        assert_eq!(t.long_still_count, 1); // não conta de novo
        t = track_fix(&t, &fix(38.71, LONG_STILL_MS + 120_000)); // andou: fecha o período
        assert_eq!(t.long_still_ms, LONG_STILL_MS + 60_000);
        assert_eq!(t.accuracy_count, 5);
        assert_eq!(t.accuracy_sum, 50.0);
    }

    #[test]
    fn parada_curta_nao_conta() {
        let mut t = new_track(0);
        t = track_fix(&t, &fix(38.7, 0));
        t = track_fix(&t, &fix(38.7, 200_000));
        t = track_fix(&t, &fix(38.72, 250_000));
        assert_eq!((t.long_still_count, t.long_still_ms), (0, 0));
    }

    #[test]
    fn trechos_permanencia_pausas_e_recalculos() {
        let mut t = new_track(1_000);
        t = track_arrive(&t, 601_000);
        assert_eq!(
            t.legs[0],
            TrackedLeg {
                actual_seconds: Some(600.0),
                actual_dwell_seconds: None
            }
        );
        t = track_leave(&t, 901_000);
        assert_eq!(t.legs[0].actual_dwell_seconds, Some(300.0));
        assert_eq!((t.leg_started_at, t.arrived_at), (901_000, None));
        // Sair sem ter chegado só reinicia o trecho.
        let fresh = track_leave(&new_track(0), 5_000);
        assert_eq!((fresh.leg_started_at, fresh.legs.len()), (5_000, 0));

        t = track_pause(&t, 1_000_000);
        t = track_pause(&t, 1_100_000); // pausar de novo não conta
        assert_eq!(t.pauses, 1);
        t = track_resume(&t, 1_060_000);
        assert_eq!((t.paused_ms, t.pause_since), (60_000, None));
        t = track_reroute(&t);
        assert_eq!(t.reroutes, 1);
    }

    #[test]
    fn relatorio_so_com_numeros() {
        let mut t = new_track(0);
        t = track_arrive(&t, 600_000);
        t = track_pause(&t, 700_000); // pausa em aberto: fecha no fim
        t = track_fix(&t, &Fix::new(38.7, -9.14, 700_000, 20.0));
        let log = {
            let mut l = new_trip_log(0);
            l.meters = 12_345.0;
            l
        };
        let summary = summarize_trip(&log, None, 1_000_000, 2);
        let planned = [
            PlannedLeg {
                seconds: 540.4,
                meters: Some(4000.6),
                dwell_seconds: 300.0,
                rest_break: false,
            },
            PlannedLeg {
                seconds: 600.0,
                meters: None,
                dwell_seconds: 0.0,
                rest_break: true,
            },
        ];
        let extra = ReportExtra {
            stops_planned: 2,
            round_trip: true,
            has_end: false,
            rest_breaks: 1,
            rest_break_minutes: 15,
            heading_up: true,
        };
        let r = trip_report_of(&t, &summary, &planned, &extra, 1_000_000);
        assert_eq!(r.pauses_used, 1);
        assert_eq!(r.paused_seconds, 300.0);
        assert_eq!(r.average_gps_accuracy_m, Some(20.0));
        assert_eq!(r.legs.len(), 2);
        assert_eq!(r.legs[0].planned_seconds, Some(540.0));
        assert_eq!(r.legs[0].planned_meters, Some(4001.0));
        assert_eq!(r.legs[0].actual_seconds, Some(600.0));
        assert_eq!(r.legs[1].planned_meters, None);
        assert_eq!(r.legs[1].actual_seconds, None);
        assert!(r.legs[1].rest_break);
        assert!(r.average_kmh.is_some_and(|k| k <= 400.0));
        assert!(!is_trivial_trip(&r));
    }

    #[test]
    fn viagem_quase_sem_numeros_e_trivial() {
        let log = new_trip_log(0);
        let s = summarize_trip(&log, None, 60_000, 0);
        let extra = ReportExtra {
            stops_planned: 0,
            round_trip: false,
            has_end: false,
            rest_breaks: 0,
            rest_break_minutes: 0,
            heading_up: false,
        };
        let r = trip_report_of(&new_track(0), &s, &[], &extra, 60_000);
        assert!(is_trivial_trip(&r));
        assert_eq!(r.average_gps_accuracy_m, None);
        assert!(r.legs.is_empty());
    }
}
