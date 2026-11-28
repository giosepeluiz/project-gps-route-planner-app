//! Horários de uma sequência já ordenada: saída, chegada e saída de cada
//! trecho, com permanência nas paradas e pausas para descanso.
//! Port de `src/lib/plan.ts` do site.
//!
//! Os instantes são milissegundos desde 1970 (UTC), como o `Date` do site.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::coords::LatLng;
use crate::geo::estimate_seconds;
use crate::MAX_DWELL_MINUTES;

/// Um local da sequência (início, parada ou fim).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub id: String,
    pub lat: f64,
    pub lng: f64,
    /// Tempo de permanência, em minutos (0 = só passa). Início e fim ficam em 0.
    #[serde(default)]
    pub dwell_minutes: f64,
}

impl Place {
    pub fn point(&self) -> LatLng {
        LatLng::new(self.lat, self.lng)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeMode {
    Depart,
    Arrive,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegTime {
    pub seconds: f64,
    /// `true` quando o tempo veio da estimativa por distância.
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanLeg {
    pub from: String,
    pub to: String,
    pub seconds: f64,
    pub arrive_at_ms: i64,
    /// Tempo parado no destino do trecho (permanência).
    pub dwell_seconds: f64,
    /// Saída do destino do trecho: chegada + permanência.
    pub leave_at_ms: i64,
    /// Pausa para descanso no caminho deste trecho (já somada à chegada).
    pub break_seconds: f64,
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub legs: Vec<PlanLeg>,
    /// Duração total: direção + permanência + pausas.
    pub total_seconds: f64,
    /// Só o tempo dirigindo.
    pub drive_seconds: f64,
    pub dwell_seconds: f64,
    pub break_seconds: f64,
    pub depart_at_ms: i64,
    pub arrive_at_ms: i64,
    pub has_estimates: bool,
}

/// Permanência de um local em segundos (valores inválidos viram 0).
pub fn dwell_seconds_of(dwell_minutes: f64) -> f64 {
    if !dwell_minutes.is_finite() || dwell_minutes <= 0.0 {
        return 0.0;
    }
    dwell_minutes.min(f64::from(MAX_DWELL_MINUTES)).round() * 60.0
}

/// Último recurso, usado enquanto os serviços não respondem.
pub fn estimate_leg_time(from: &Place, to: &Place) -> LegTime {
    if from.id == to.id {
        LegTime {
            seconds: 0.0,
            estimated: false,
        }
    } else {
        LegTime {
            seconds: estimate_seconds(from.point(), to.point()),
            estimated: true,
        }
    }
}

/// Soma os tempos de uma sequência de locais (início, paradas e fim).
pub fn sequence_seconds(sequence: &[Place], leg_time: impl Fn(&Place, &Place) -> LegTime) -> f64 {
    sequence.windows(2).map(|w| leg_time(&w[0], &w[1]).seconds).sum()
}

/// Monta os horários de uma sequência já ordenada.
///
/// Cada parada intermediária soma a sua permanência; no último local a rota
/// termina, então a permanência dele não conta. No modo "Chegar até", a saída
/// é a chegada menos a duração total.
///
/// - `breaks`: pausa para descanso (segundos) por trecho.
/// - `arrive_leg`: no modo `Arrive`, o trecho cuja chegada deve cair em `at_ms`
///   (a chegada a uma parada específica). Sem ele, vale a chegada ao fim.
pub fn compute_plan(
    sequence: &[Place],
    mode: TimeMode,
    at_ms: i64,
    leg_time: impl Fn(&Place, &Place) -> LegTime,
    breaks: &BTreeMap<usize, u32>,
    arrive_leg: Option<usize>,
) -> Plan {
    let times: Vec<LegTime> = sequence.windows(2).map(|w| leg_time(&w[0], &w[1])).collect();
    let last = sequence.len().saturating_sub(1);
    let dwells: Vec<f64> = sequence
        .iter()
        .enumerate()
        .map(|(i, p)| {
            if i == 0 || i == last {
                0.0
            } else {
                dwell_seconds_of(p.dwell_minutes)
            }
        })
        .collect();
    let drive_seconds: f64 = times.iter().map(|t| t.seconds).sum();
    let dwell_seconds: f64 = dwells.iter().sum();
    let leg_breaks: Vec<f64> = (0..times.len())
        .map(|i| f64::from(breaks.get(&i).copied().unwrap_or(0)))
        .collect();
    let break_seconds: f64 = leg_breaks.iter().sum();
    let total_seconds = drive_seconds + dwell_seconds + break_seconds;

    // Até a chegada do trecho escolhido: direção e pausas dos trechos até ele, e
    // as permanências nas paradas anteriores.
    let anchor = arrive_leg.filter(|&l| l < times.len());
    let seconds_to_anchor = match anchor {
        None => total_seconds,
        Some(a) => (0..=a)
            .map(|i| times[i].seconds + leg_breaks[i] + if i < a { dwells[i + 1] } else { 0.0 })
            .sum(),
    };
    let depart_at_ms = match mode {
        TimeMode::Depart => at_ms,
        TimeMode::Arrive => at_ms - (seconds_to_anchor * 1000.0).round() as i64,
    };

    let mut clock = depart_at_ms;
    let legs: Vec<PlanLeg> = times
        .iter()
        .enumerate()
        .map(|(i, t)| {
            clock += ((t.seconds + leg_breaks[i]) * 1000.0).round() as i64;
            let arrive_at_ms = clock;
            let dwell = dwells[i + 1];
            clock += (dwell * 1000.0).round() as i64;
            PlanLeg {
                from: sequence[i].id.clone(),
                to: sequence[i + 1].id.clone(),
                seconds: t.seconds,
                arrive_at_ms,
                dwell_seconds: dwell,
                leave_at_ms: clock,
                break_seconds: leg_breaks[i],
                estimated: t.estimated,
            }
        })
        .collect();

    Plan {
        legs,
        total_seconds,
        drive_seconds,
        dwell_seconds,
        break_seconds,
        depart_at_ms,
        arrive_at_ms: clock,
        has_estimates: times.iter().any(|t| t.estimated),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, dwell: f64) -> Place {
        Place {
            id: id.into(),
            lat: 0.0,
            lng: 0.0,
            dwell_minutes: dwell,
        }
    }

    fn ten_minutes(_: &Place, _: &Place) -> LegTime {
        LegTime {
            seconds: 600.0,
            estimated: false,
        }
    }

    const AT: i64 = 1_790_000_000_000;

    #[test]
    fn permanencia_invalida_vira_zero_e_limita_a_12_horas() {
        assert_eq!(dwell_seconds_of(f64::NAN), 0.0);
        assert_eq!(dwell_seconds_of(-5.0), 0.0);
        assert_eq!(dwell_seconds_of(15.4), 900.0);
        assert_eq!(dwell_seconds_of(99_999.0), 720.0 * 60.0);
    }

    #[test]
    fn saindo_soma_direcao_permanencia_e_ignora_a_do_ultimo() {
        let seq = [p("S", 0.0), p("A", 10.0), p("E", 30.0)];
        let plan = compute_plan(&seq, TimeMode::Depart, AT, ten_minutes, &BTreeMap::new(), None);
        assert_eq!(plan.drive_seconds, 1200.0);
        assert_eq!(plan.dwell_seconds, 600.0); // a permanência do último local não conta
        assert_eq!(plan.total_seconds, 1800.0);
        assert_eq!(plan.depart_at_ms, AT);
        assert_eq!(plan.legs[0].arrive_at_ms, AT + 600_000);
        assert_eq!(plan.legs[0].leave_at_ms, AT + 1_200_000);
        assert_eq!(plan.legs[1].arrive_at_ms, AT + 1_800_000);
        assert_eq!(plan.arrive_at_ms, AT + 1_800_000);
        assert!(!plan.has_estimates);
    }

    #[test]
    fn chegando_a_saida_e_a_chegada_menos_a_duracao() {
        let seq = [p("S", 0.0), p("A", 10.0), p("E", 0.0)];
        let plan = compute_plan(&seq, TimeMode::Arrive, AT, ten_minutes, &BTreeMap::new(), None);
        assert_eq!(plan.depart_at_ms, AT - 1_800_000);
        assert_eq!(plan.arrive_at_ms, AT);
    }

    #[test]
    fn pausas_somam_a_chegada_do_trecho_e_ao_total() {
        let seq = [p("S", 0.0), p("A", 0.0), p("B", 0.0), p("E", 0.0)];
        let plain = compute_plan(&seq, TimeMode::Depart, AT, ten_minutes, &BTreeMap::new(), None);
        let with = compute_plan(
            &seq,
            TimeMode::Depart,
            AT,
            ten_minutes,
            &BTreeMap::from([(1, 900)]),
            None,
        );
        assert_eq!(with.total_seconds, plain.total_seconds + 900.0);
        assert_eq!(with.break_seconds, 900.0);
        assert_eq!(with.legs[0].arrive_at_ms, plain.legs[0].arrive_at_ms);
        assert_eq!(with.legs[1].arrive_at_ms, plain.legs[1].arrive_at_ms + 900_000);
        assert_eq!(with.legs[1].break_seconds, 900.0);
    }

    #[test]
    fn chegada_numa_parada_especifica() {
        let seq = [p("S", 0.0), p("A", 10.0), p("B", 5.0), p("E", 0.0)];
        let plan = compute_plan(
            &seq,
            TimeMode::Arrive,
            AT,
            ten_minutes,
            &BTreeMap::from([(1, 900)]),
            Some(1),
        );
        // Chegar em B na hora pedida: 10 min até A + 10 min lá + 15 min de pausa + 10 min até B = 45 min antes.
        assert_eq!(plan.legs[1].arrive_at_ms, AT);
        assert_eq!(plan.depart_at_ms, AT - 45 * 60_000);
    }

    #[test]
    fn estimativa_e_marcada_e_o_mesmo_local_custa_zero() {
        let a = Place {
            id: "A".into(),
            lat: 38.7,
            lng: -9.1,
            dwell_minutes: 0.0,
        };
        let b = Place {
            id: "B".into(),
            lat: 38.8,
            lng: -9.2,
            dwell_minutes: 0.0,
        };
        assert!(estimate_leg_time(&a, &b).estimated);
        assert_eq!(
            estimate_leg_time(&a, &a),
            LegTime {
                seconds: 0.0,
                estimated: false
            }
        );
        let plan = compute_plan(
            &[a.clone(), b.clone()],
            TimeMode::Depart,
            AT,
            estimate_leg_time,
            &BTreeMap::new(),
            None,
        );
        assert!(plan.has_estimates);
        assert_eq!(sequence_seconds(&[a, b], estimate_leg_time), plan.drive_seconds);
    }
}
