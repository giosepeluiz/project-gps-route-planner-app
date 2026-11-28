//! Locais travados: id da parada → posição na visita (0 = primeira parada).
//! Um local travado fica na posição dele; os demais são otimizados em volta.
//! Port de `src/lib/locks.ts` do site.

use std::collections::{BTreeMap, HashSet};

pub type Locks = BTreeMap<String, usize>;

/// Remove travas de paradas que não existem mais, fora da faixa ou em posição repetida.
pub fn clean_locks(stop_ids: &[String], locks: &Locks) -> Locks {
    let mut result = Locks::new();
    let mut taken = HashSet::new();
    for id in stop_ids {
        let Some(&position) = locks.get(id) else { continue };
        if position >= stop_ids.len() || !taken.insert(position) {
            continue;
        }
        result.insert(id.clone(), position);
    }
    result
}

/// Arrastar e soltar: move a parada de `from` para `to` na ordem exibida.
/// A parada arrastada fica travada onde foi solta, e as que já estavam
/// travadas acompanham o deslocamento (continuam onde aparecem na lista).
pub fn move_stop(displayed: &[String], locks: &Locks, from: usize, to: usize) -> (Vec<String>, Locks) {
    let mut order = displayed.to_vec();
    if from >= order.len() || to >= order.len() {
        return (order, locks.clone());
    }
    let moved = order.remove(from);
    order.insert(to, moved.clone());
    let next = order
        .iter()
        .enumerate()
        .filter(|(_, id)| **id == moved || locks.contains_key(*id))
        .map(|(index, id)| (id.clone(), index))
        .collect();
    (order, next)
}

/// Trava a parada na posição em que está aparecendo, ou destrava.
pub fn toggle_lock(displayed: &[String], locks: &Locks, id: &str) -> Locks {
    let mut next = locks.clone();
    if next.remove(id).is_some() {
        return next;
    }
    if let Some(index) = displayed.iter().position(|d| d == id) {
        next.insert(id.to_owned(), index);
    }
    next
}

/// Ao remover uma parada, as travadas depois dela sobem uma posição.
pub fn remove_from_locks(displayed: &[String], locks: &Locks, removed: &str) -> Locks {
    let removed_index = displayed.iter().position(|d| d == removed);
    locks
        .iter()
        .filter(|(id, _)| id.as_str() != removed)
        .map(|(id, &position)| {
            let shifted = match removed_index {
                Some(r) if position > r => position - 1,
                _ => position,
            };
            (id.clone(), shifted)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn locks(v: &[(&str, usize)]) -> Locks {
        v.iter().map(|(k, p)| (k.to_string(), *p)).collect()
    }

    #[test]
    fn limpa_travas_invalidas() {
        let cleaned = clean_locks(
            &ids(&["a", "b", "c"]),
            &locks(&[("a", 0), ("b", 0), ("c", 9), ("x", 1)]),
        );
        assert_eq!(cleaned, locks(&[("a", 0)]));
    }

    #[test]
    fn arrastar_trava_a_parada_solta() {
        let (order, l) = move_stop(&ids(&["a", "b", "c"]), &locks(&[("c", 2)]), 0, 1);
        assert_eq!(order, ids(&["b", "a", "c"]));
        assert_eq!(l, locks(&[("a", 1), ("c", 2)]));
        let (same, _) = move_stop(&ids(&["a"]), &Locks::new(), 0, 5);
        assert_eq!(same, ids(&["a"]));
    }

    #[test]
    fn trava_e_destrava() {
        let shown = ids(&["a", "b"]);
        let on = toggle_lock(&shown, &Locks::new(), "b");
        assert_eq!(on, locks(&[("b", 1)]));
        assert!(toggle_lock(&shown, &on, "b").is_empty());
    }

    #[test]
    fn remover_sobe_as_travadas_seguintes() {
        let l = remove_from_locks(
            &ids(&["a", "b", "c"]),
            &locks(&[("a", 0), ("b", 1), ("c", 2)]),
            "b",
        );
        assert_eq!(l, locks(&[("a", 0), ("c", 1)]));
    }
}
