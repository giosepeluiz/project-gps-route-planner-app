//! Pausas para descanso: um tempo parado no caminho, sem local próprio. Cada
//! pausa fica num trecho da visita (travada na posição) e soma o tempo dela ao
//! horário de chegada do trecho. Duas pausas não podem ficar juntas.
//! Port de `src/lib/breaks.ts` do site.

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::MAX_DWELL_MINUTES;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestBreak {
    pub id: String,
    /// Duração da pausa, em minutos.
    pub minutes: u32,
    /// Trecho da pausa: quantas paradas vêm antes dela. 0 = entre o início e
    /// a primeira parada; n = entre a última parada e o fim.
    pub after: usize,
}

/// Duração sugerida de uma pausa nova.
pub const DEFAULT_BREAK_MINUTES: u32 = 15;

impl RestBreak {
    pub fn is_valid(&self) -> bool {
        !self.id.is_empty()
            && self.id.chars().count() <= 64
            && (1..=MAX_DWELL_MINUTES).contains(&self.minutes)
    }
}

/// Quantos trechos a rota tem: um por parada, mais o trecho até o fim (se houver fim).
pub fn leg_count_of(stop_count: usize, has_final: bool) -> usize {
    stop_count + usize::from(has_final)
}

/// Pausas válidas para a rota atual: cada uma num trecho que existe, uma por
/// trecho (pausas que caírem no mesmo trecho, por exemplo depois de remover
/// uma parada, viram uma só, somando o tempo), em ordem.
pub fn normalize_breaks(breaks: &[RestBreak], stop_count: usize, has_final: bool) -> Vec<RestBreak> {
    let legs = leg_count_of(stop_count, has_final);
    if legs == 0 {
        return Vec::new();
    }
    let mut by_leg: BTreeMap<usize, RestBreak> = BTreeMap::new();
    for b in breaks {
        let after = b.after.min(legs - 1);
        match by_leg.get_mut(&after) {
            Some(existing) => existing.minutes = (existing.minutes + b.minutes).min(MAX_DWELL_MINUTES),
            None => {
                by_leg.insert(after, RestBreak { after, ..b.clone() });
            }
        }
    }
    by_leg.into_values().collect()
}

/// Pausa em segundos por trecho, para o cálculo dos horários.
pub fn break_seconds_by_leg(breaks: &[RestBreak]) -> BTreeMap<usize, u32> {
    let mut map = BTreeMap::new();
    for b in breaks {
        *map.entry(b.after).or_insert(0) += b.minutes * 60;
    }
    map
}

/// Trechos livres para uma pausa nova (ou para mover a pausa `ignore_id`).
pub fn free_legs(breaks: &[RestBreak], leg_count: usize, ignore_id: Option<&str>) -> Vec<usize> {
    let taken: HashSet<usize> = breaks
        .iter()
        .filter(|b| Some(b.id.as_str()) != ignore_id)
        .map(|b| b.after)
        .collect();
    (0..leg_count).filter(|i| !taken.contains(i)).collect()
}

/// Ao remover a parada da posição `index`, as pausas depois dela sobem um trecho.
pub fn shift_breaks_after_removal(breaks: &[RestBreak], index: usize) -> Vec<RestBreak> {
    breaks
        .iter()
        .map(|b| {
            if b.after > index {
                RestBreak {
                    after: b.after - 1,
                    ..b.clone()
                }
            } else {
                b.clone()
            }
        })
        .collect()
}

// ---------- Lista com paradas e pausas juntas ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// Uma parada (guarda o id e a posição na lista de paradas).
    Stop {
        id: String,
        index: usize,
    },
    Break(RestBreak),
}

/// Paradas e pausas na ordem da visita: a pausa do trecho i vem antes da parada i.
pub fn rows_of(stop_ids: &[String], breaks: &[RestBreak]) -> Vec<Row> {
    let mut rows = Vec::new();
    for i in 0..=stop_ids.len() {
        rows.extend(breaks.iter().filter(|b| b.after == i).cloned().map(Row::Break));
        if i < stop_ids.len() {
            rows.push(Row::Stop {
                id: stop_ids[i].clone(),
                index: i,
            });
        }
    }
    rows
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveFailure {
    Adjacent,
    Edge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowMove {
    /// A parada mudou de posição entre as paradas: (de, para).
    pub stop_move: Option<(usize, usize)>,
    pub breaks: Vec<RestBreak>,
}

/// Arrastar uma linha da lista (parada ou pausa) de `from` para `to`. As
/// pausas ficam onde estão na lista; a nova posição de cada uma é contada pelas
/// paradas antes dela. Duas pausas juntas não valem.
pub fn move_row(rows: &[Row], from: usize, to: usize, leg_count: usize) -> Result<RowMove, MoveFailure> {
    let current_breaks = || {
        rows.iter().filter_map(|r| {
            if let Row::Break(b) = r {
                Some(b.clone())
            } else {
                None
            }
        })
    };
    if from == to || from >= rows.len() || to >= rows.len() {
        return Ok(RowMove {
            stop_move: None,
            breaks: current_breaks().collect(),
        });
    }
    let mut next = rows.to_vec();
    let moved = next.remove(from);
    next.insert(to, moved.clone());

    let mut breaks = Vec::new();
    let mut stops_seen = 0;
    for row in &next {
        match row {
            Row::Stop { .. } => stops_seen += 1,
            Row::Break(b) => breaks.push(RestBreak {
                after: stops_seen,
                ..b.clone()
            }),
        }
    }
    let mut legs = HashSet::new();
    for b in &breaks {
        if b.after >= leg_count {
            return Err(MoveFailure::Edge);
        }
        if !legs.insert(b.after) {
            return Err(MoveFailure::Adjacent);
        }
    }

    let mut stop_move = None;
    if let Row::Stop { index, .. } = &moved {
        let new_index = next
            .iter()
            .filter(|r| matches!(r, Row::Stop { .. }))
            .position(|r| *r == moved);
        if let Some(new_index) = new_index.filter(|n| n != index) {
            stop_move = Some((*index, new_index));
        }
    }
    Ok(RowMove { stop_move, breaks })
}

/// Resultado de arrastar uma linha da lista: a lista nova, as travas e as pausas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reordered {
    pub stop_ids: Vec<String>,
    pub locks: crate::locks::Locks,
    pub breaks: Vec<RestBreak>,
}

/// Arrasta a linha `from` da lista (paradas e pausas juntas) para `to`.
///
/// - A parada arrastada fica travada onde foi solta, e as travadas acompanham o
///   deslocamento (como no site).
/// - As pausas ficam onde estão na lista; a posição de cada uma vem das paradas
///   antes dela. Duas pausas juntas, ou uma depois da última parada sem fim, não valem.
pub fn reorder(
    stop_ids: &[String],
    locks: &crate::locks::Locks,
    breaks: &[RestBreak],
    from: usize,
    to: usize,
    has_final: bool,
) -> Result<Reordered, MoveFailure> {
    let rows = rows_of(stop_ids, breaks);
    let moved = move_row(&rows, from, to, leg_count_of(stop_ids.len(), has_final))?;
    let (stop_ids, locks) = match moved.stop_move {
        Some((f, t)) => crate::locks::move_stop(stop_ids, locks, f, t),
        None => (stop_ids.to_vec(), locks.clone()),
    };
    Ok(Reordered {
        stop_ids,
        locks,
        breaks: moved.breaks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brk(id: &str, after: usize, minutes: u32) -> RestBreak {
        RestBreak {
            id: id.into(),
            after,
            minutes,
        }
    }

    fn stops() -> Vec<String> {
        vec!["S1".into(), "S2".into()]
    }

    fn names(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                Row::Stop { id, .. } => id.clone(),
                Row::Break(b) => b.id.clone(),
            })
            .collect()
    }

    #[test]
    fn aparecem_antes_da_parada_do_trecho() {
        let rows = rows_of(&stops(), &[brk("p", 1, 15), brk("q", 2, 15)]);
        assert_eq!(names(&rows), ["S1", "p", "S2", "q"]);
    }

    #[test]
    fn arrastar_pausa_muda_o_trecho_e_duas_juntas_nao_valem() {
        let rows = rows_of(&stops(), &[brk("p", 1, 15)]); // S1, p, S2
        let up = move_row(&rows, 1, 0, 3).unwrap(); // p, S1, S2
        assert_eq!(
            up,
            RowMove {
                stop_move: None,
                breaks: vec![brk("p", 0, 15)]
            }
        );
        let two = rows_of(&stops(), &[brk("p", 1, 15), brk("q", 2, 15)]); // S1, p, S2, q
        assert_eq!(move_row(&two, 3, 2, 3), Err(MoveFailure::Adjacent)); // S1, p, q, S2
                                                                         // Sem fim, não há trecho depois da última parada.
        assert_eq!(move_row(&rows, 1, 2, 2), Err(MoveFailure::Edge));
    }

    #[test]
    fn arrastar_parada_por_cima_da_pausa_troca_a_parada_e_a_pausa_fica() {
        let rows = rows_of(&stops(), &[brk("p", 1, 15)]); // S1, p, S2
        let moved = move_row(&rows, 0, 2, 3).unwrap(); // p, S2, S1
        assert_eq!(
            moved,
            RowMove {
                stop_move: Some((0, 1)),
                breaks: vec![brk("p", 0, 15)]
            }
        );
    }

    #[test]
    fn normaliza_dentro_dos_trechos_uma_por_trecho_em_ordem() {
        assert_eq!(
            normalize_breaks(&[brk("a", 5, 15), brk("b", 0, 15)], 2, true),
            [brk("b", 0, 15), brk("a", 2, 15)]
        );
        assert_eq!(
            normalize_breaks(&[brk("a", 1, 10), brk("b", 1, 20)], 2, false),
            [brk("a", 1, 30)]
        );
        assert!(normalize_breaks(&[brk("a", 0, 15)], 0, false).is_empty());
        assert_eq!(
            shift_breaks_after_removal(&[brk("a", 0, 15), brk("b", 2, 15)], 1),
            [brk("a", 0, 15), brk("b", 1, 15)]
        );
        assert_eq!(free_legs(&[brk("a", 1, 15)], 3, None), [0, 2]);
        assert_eq!(free_legs(&[brk("a", 1, 15)], 3, Some("a")), [0, 1, 2]);
    }

    #[test]
    fn soma_o_tempo_por_trecho_e_limita_a_12_horas() {
        let m = break_seconds_by_leg(&[brk("a", 1, 10), brk("b", 1, 5)]);
        assert_eq!(m.get(&1), Some(&900));
        let big = normalize_breaks(&[brk("a", 0, 700), brk("b", 0, 700)], 1, false);
        assert_eq!(big[0].minutes, MAX_DWELL_MINUTES);
        assert!(!brk("x", 0, 0).is_valid());
        assert!(brk("x", 0, 20).is_valid());
    }
}

#[cfg(test)]
mod reorder_tests {
    use super::*;
    use crate::locks::Locks;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn arrastar_parada_trava_onde_soltou_e_pausa_fica_no_trecho() {
        let breaks = [RestBreak {
            id: "p".into(),
            after: 1,
            minutes: 15,
        }];
        // Lista: a, p, b, c  →  arrasta "a" (linha 0) para o fim (linha 3).
        let r = reorder(&ids(&["a", "b", "c"]), &Locks::new(), &breaks, 0, 3, true).unwrap();
        assert_eq!(r.stop_ids, ids(&["b", "c", "a"]));
        assert_eq!(r.locks.get("a"), Some(&2));
        // A pausa continua na mesma posição da lista (depois da primeira parada → trecho 1).
        assert_eq!(r.breaks[0].after, 0);
    }

    #[test]
    fn arrastar_so_a_pausa_nao_mexe_nas_paradas_nem_nas_travas() {
        let breaks = [RestBreak {
            id: "p".into(),
            after: 1,
            minutes: 15,
        }];
        let locks = Locks::from([("b".to_string(), 1)]);
        let r = reorder(&ids(&["a", "b"]), &locks, &breaks, 1, 0, true).unwrap();
        assert_eq!(r.stop_ids, ids(&["a", "b"]));
        assert_eq!(r.locks, locks);
        assert_eq!(r.breaks[0].after, 0);
    }

    #[test]
    fn recusa_pausas_juntas_e_pausa_depois_da_ultima_sem_fim() {
        let two = [
            RestBreak {
                id: "p".into(),
                after: 1,
                minutes: 15,
            },
            RestBreak {
                id: "q".into(),
                after: 2,
                minutes: 15,
            },
        ];
        // a, p, b, q  →  arrasta "q" (linha 3) para a linha 2: p, q ficam juntas.
        assert_eq!(
            reorder(&ids(&["a", "b"]), &Locks::new(), &two, 3, 2, true),
            Err(MoveFailure::Adjacent)
        );
        let one = [RestBreak {
            id: "p".into(),
            after: 1,
            minutes: 15,
        }];
        // Sem fim, não há trecho depois da última parada.
        assert_eq!(
            reorder(&ids(&["a", "b"]), &Locks::new(), &one, 1, 2, false),
            Err(MoveFailure::Edge)
        );
    }

    #[test]
    fn mesma_linha_ou_fora_da_lista_nao_muda_nada() {
        let r = reorder(&ids(&["a", "b"]), &Locks::new(), &[], 1, 1, true).unwrap();
        assert_eq!(r.stop_ids, ids(&["a", "b"]));
        let r = reorder(&ids(&["a", "b"]), &Locks::new(), &[], 0, 9, true).unwrap();
        assert_eq!(r.stop_ids, ids(&["a", "b"]));
    }
}
