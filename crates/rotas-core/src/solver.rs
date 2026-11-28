//! Ordenação das paradas sobre uma matriz de tempos ASSIMÉTRICA (segundos).
//!
//! - Até 10 paradas: solução exata (Held-Karp com início e fim fixos).
//! - De 11 a 20: heurística (vizinho mais próximo + 2-opt + Or-opt), com
//!   limite de iterações e de tempo. A ordem é aproximada.
//!
//! A ordem NUNCA vem da IA: vem daqui.
//!
//! Port de `src/lib/solver.ts` do site (0.8.2), com o mesmo comportamento.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// Até quantas paradas a ordem é exata.
pub const EXACT_MAX_STOPS: usize = 10;

/// Faixa de 15 minutos, em milissegundos (a matriz é recalculada quando a faixa muda).
pub const SLOT_MS: i64 = 15 * 60 * 1000;

/// Faixa de 15 minutos de um instante (milissegundos desde 1970, UTC).
pub fn time_slot(epoch_ms: i64) -> i64 {
    epoch_ms.div_euclid(SLOT_MS)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteProblem {
    /// `matrix[i][j]` = segundos de i até j.
    pub matrix: Vec<Vec<f64>>,
    /// Índice do ponto de partida.
    pub start: usize,
    /// Índices das paradas, na ordem digitada.
    pub stops: Vec<usize>,
    /// Índice do ponto final (pode ser igual a `start`, em ida e volta) ou
    /// `None` para terminar na última parada.
    pub end: Option<usize>,
    /// Paradas travadas: posição na visita (0 = primeira parada) → índice da parada.
    #[serde(default)]
    pub fixed: BTreeMap<usize, usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteSolution {
    /// Paradas na ordem de visita.
    pub order: Vec<usize>,
    /// Tempo total em segundos, do início ao fim.
    pub cost: f64,
    /// `true` quando a ordem é comprovadamente a melhor.
    pub exact: bool,
}

#[derive(Debug, Clone)]
pub struct SolveOptions {
    pub exact_max_stops: usize,
    pub max_iterations: usize,
    pub time_limit: Duration,
}

impl Default for SolveOptions {
    fn default() -> Self {
        Self {
            exact_max_stops: EXACT_MAX_STOPS,
            max_iterations: 200,
            time_limit: Duration::from_millis(250),
        }
    }
}

impl RouteProblem {
    /// Posição travada de cada parada (por índice da parada), só as válidas.
    fn locked_positions(&self) -> HashMap<usize, usize> {
        self.fixed
            .iter()
            .filter_map(|(&position, &stop)| {
                (position < self.stops.len() && self.stops.contains(&stop)).then_some((stop, position))
            })
            .collect()
    }

    /// A ordem respeita todas as travas?
    pub fn respects_locks(&self, order: &[usize]) -> bool {
        self.locked_positions()
            .iter()
            .all(|(&stop, &position)| order.get(position) == Some(&stop))
    }

    /// Tempo total de uma ordem de visita.
    pub fn route_cost(&self, order: &[usize]) -> f64 {
        let mut cost = 0.0;
        let mut previous = self.start;
        for &stop in order {
            cost += self.matrix[previous][stop];
            previous = stop;
        }
        if let Some(end) = self.end {
            cost += self.matrix[previous][end];
        }
        cost
    }
}

/// Held-Karp: programação dinâmica sobre subconjuntos de paradas.
pub fn solve_exact(problem: &RouteProblem) -> RouteSolution {
    let RouteProblem {
        matrix,
        start,
        stops,
        end,
        ..
    } = problem;
    let n = stops.len();
    if n == 0 {
        return RouteSolution {
            order: vec![],
            cost: problem.route_cost(&[]),
            exact: true,
        };
    }
    assert!(n <= 20, "Held-Karp com {n} paradas usaria memória demais");

    // Travas: a parada j só entra na posição dela, e a posição travada só aceita a parada dela.
    let lock_of = problem.locked_positions();
    let owner_of: HashMap<usize, usize> = lock_of.iter().map(|(&s, &p)| (p, s)).collect();
    let allowed = |j: usize, position: usize| match lock_of.get(&stops[j]) {
        Some(&lock) => lock == position,
        None => !owner_of.contains_key(&position),
    };

    let size = 1usize << n;
    // best[mask * n + j]: menor tempo saindo do início, visitando `mask` e terminando na parada j.
    let mut best = vec![f64::INFINITY; size * n];
    let mut parent = vec![-1i8; size * n];

    for j in 0..n {
        if allowed(j, 0) {
            best[(1 << j) * n + j] = matrix[*start][stops[j]];
        }
    }

    for mask in 1..size {
        let position = mask.count_ones() as usize;
        for j in 0..n {
            if mask & (1 << j) == 0 {
                continue;
            }
            let current = best[mask * n + j];
            if current == f64::INFINITY {
                continue;
            }
            for k in 0..n {
                if mask & (1 << k) != 0 || !allowed(k, position) {
                    continue;
                }
                let next = mask | (1 << k);
                let candidate = current + matrix[stops[j]][stops[k]];
                if candidate < best[next * n + k] {
                    best[next * n + k] = candidate;
                    parent[next * n + k] = j as i8;
                }
            }
        }
    }

    let full = size - 1;
    let mut best_cost = f64::INFINITY;
    let mut last = 0usize;
    for j in 0..n {
        let tail = end.map_or(0.0, |e| matrix[stops[j]][e]);
        let total = best[full * n + j] + tail;
        if total < best_cost {
            best_cost = total;
            last = j;
        }
    }

    let mut order = Vec::with_capacity(n);
    let mut mask = full;
    let mut j = last as i8;
    while j != -1 {
        let ju = j as usize;
        order.push(stops[ju]);
        let previous = parent[mask * n + ju];
        mask ^= 1 << ju;
        j = previous;
    }
    order.reverse();
    RouteSolution {
        order,
        cost: best_cost,
        exact: true,
    }
}

/// Vizinho mais próximo: sempre vai para a parada mais perto da atual.
pub fn nearest_neighbor(problem: &RouteProblem) -> Vec<usize> {
    let matrix = &problem.matrix;
    let lock_of = problem.locked_positions();
    let owner_of: HashMap<usize, usize> = lock_of.iter().map(|(&s, &p)| (p, s)).collect();
    // As travadas ficam fora da escolha: entram direto na posição delas.
    let mut remaining: Vec<usize> = problem
        .stops
        .iter()
        .copied()
        .filter(|s| !lock_of.contains_key(s))
        .collect();
    let mut order = Vec::with_capacity(problem.stops.len());
    let mut current = problem.start;
    for position in 0..problem.stops.len() {
        if let Some(&owner) = owner_of.get(&position) {
            current = owner;
        } else {
            if remaining.is_empty() {
                break;
            }
            let mut pick = 0;
            for i in 1..remaining.len() {
                if matrix[current][remaining[i]] < matrix[current][remaining[pick]] {
                    pick = i;
                }
            }
            current = remaining.remove(pick);
        }
        order.push(current);
    }
    order
}

/// Heurística: vizinho mais próximo, melhorado por 2-opt (inverte um trecho) e
/// Or-opt (move um bloco de 1 a 3 paradas), até não haver ganho ou estourar o
/// limite. Como a matriz é assimétrica, cada candidato é reavaliado por inteiro.
pub fn solve_heuristic(problem: &RouteProblem, options: &SolveOptions) -> RouteSolution {
    let deadline = Instant::now() + options.time_limit;

    let mut order = nearest_neighbor(problem);
    let mut cost = problem.route_cost(&order);
    let n = order.len();
    let has_locks = !problem.locked_positions().is_empty();
    let acceptable = |candidate: &[usize]| !has_locks || problem.respects_locks(candidate);

    for _ in 0..options.max_iterations {
        let mut improved = false;

        // 2-opt: inverte o trecho [i, j].
        for i in 0..n.saturating_sub(1) {
            for j in (i + 1)..n {
                let mut candidate = order.clone();
                candidate[i..=j].reverse();
                if !acceptable(&candidate) {
                    continue;
                }
                let candidate_cost = problem.route_cost(&candidate);
                if candidate_cost < cost {
                    order = candidate;
                    cost = candidate_cost;
                    improved = true;
                }
            }
        }

        // Or-opt: tira um bloco de 1 a 3 paradas e encaixa em outra posição.
        for length in 1..=3usize {
            let mut i = 0;
            while i + length <= n {
                let block: Vec<usize> = order[i..i + length].to_vec();
                let rest: Vec<usize> = order[..i]
                    .iter()
                    .chain(order[i + length..].iter())
                    .copied()
                    .collect();
                for position in 0..=rest.len() {
                    if position == i {
                        continue;
                    }
                    let candidate: Vec<usize> = rest[..position]
                        .iter()
                        .chain(block.iter())
                        .chain(rest[position..].iter())
                        .copied()
                        .collect();
                    if !acceptable(&candidate) {
                        continue;
                    }
                    let candidate_cost = problem.route_cost(&candidate);
                    if candidate_cost < cost {
                        order = candidate;
                        cost = candidate_cost;
                        improved = true;
                        break;
                    }
                }
                i += 1;
            }
        }

        if !improved || Instant::now() > deadline {
            break;
        }
    }

    RouteSolution {
        order,
        cost,
        exact: false,
    }
}

/// Escolhe o método pelo número de paradas.
pub fn solve_route(problem: &RouteProblem, options: &SolveOptions) -> RouteSolution {
    if problem.stops.len() <= options.exact_max_stops {
        solve_exact(problem)
    } else {
        solve_heuristic(problem, options)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrivalPlan {
    /// Saída calculada (milissegundos desde 1970, UTC).
    pub depart_at_ms: i64,
    pub solution: RouteSolution,
    pub iterations: usize,
    /// `true` quando a saída parou de mudar de faixa de 15 minutos.
    pub converged: bool,
}

/// Modo "Chegar até": saída = chegada − duração total. Como a duração depende
/// do horário de saída (trânsito), repete até a saída ficar na mesma faixa de
/// 15 minutos, em no máximo `max_iterations` vezes (o site usa 3).
///
/// `extra_seconds` é o tempo fora do volante (permanência nas paradas) que
/// também sai antes da chegada.
pub fn plan_arrival<E>(
    arrive_at_ms: i64,
    mut solve_at: impl FnMut(i64) -> Result<RouteSolution, E>,
    max_iterations: usize,
    extra_seconds: impl Fn(&RouteSolution) -> f64,
) -> Result<ArrivalPlan, E> {
    let mut depart_at_ms = arrive_at_ms;
    let mut solution = solve_at(depart_at_ms)?;
    let mut iterations = 1;

    loop {
        let total_ms = ((solution.cost + extra_seconds(&solution)) * 1000.0).round() as i64;
        let next_depart = arrive_at_ms - total_ms;
        let same_slot = time_slot(next_depart) == time_slot(depart_at_ms);
        depart_at_ms = next_depart;
        if same_slot {
            return Ok(ArrivalPlan {
                depart_at_ms,
                solution,
                iterations,
                converged: true,
            });
        }
        if iterations >= max_iterations {
            return Ok(ArrivalPlan {
                depart_at_ms,
                solution,
                iterations,
                converged: false,
            });
        }
        solution = solve_at(depart_at_ms)?;
        iterations += 1;
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrivalResult<S> {
    pub depart_at_ms: i64,
    pub solved: S,
    pub iterations: usize,
    /// `true` quando a saída parou de mudar de faixa de 15 minutos.
    pub converged: bool,
}

/// Como [`plan_arrival`], mas com a resolução assíncrona (a matriz vem da
/// rede) e devolvendo o que `solve_at` quiser guardar (`S`: a solução e a
/// matriz usada, por exemplo). `total_seconds` dá a duração total de um `S`,
/// com o tempo parado nas paradas.
pub async fn plan_arrival_async<S, E, Fut>(
    arrive_at_ms: i64,
    mut solve_at: impl FnMut(i64) -> Fut,
    max_iterations: usize,
    total_seconds: impl Fn(&S) -> f64,
) -> Result<ArrivalResult<S>, E>
where
    Fut: std::future::Future<Output = Result<S, E>>,
{
    let mut depart_at_ms = arrive_at_ms;
    let mut solved = solve_at(depart_at_ms).await?;
    let mut iterations = 1;

    loop {
        let next_depart = arrive_at_ms - (total_seconds(&solved) * 1000.0).round() as i64;
        let same_slot = time_slot(next_depart) == time_slot(depart_at_ms);
        depart_at_ms = next_depart;
        if same_slot {
            return Ok(ArrivalResult {
                depart_at_ms,
                solved,
                iterations,
                converged: true,
            });
        }
        if iterations >= max_iterations {
            return Ok(ArrivalResult {
                depart_at_ms,
                solved,
                iterations,
                converged: false,
            });
        }
        solved = solve_at(depart_at_ms).await?;
        iterations += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gerador simples e determinístico (sem dependências) para matrizes de teste.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) % 3600) as f64 + 60.0
        }
    }

    fn random_matrix(size: usize, seed: u64) -> Vec<Vec<f64>> {
        let mut rng = Lcg(seed);
        (0..size)
            .map(|i| (0..size).map(|j| if i == j { 0.0 } else { rng.next() }).collect())
            .collect()
    }

    fn problem(matrix: Vec<Vec<f64>>, stops: usize, end: Option<usize>) -> RouteProblem {
        RouteProblem {
            matrix,
            start: 0,
            stops: (1..=stops).collect(),
            end,
            fixed: BTreeMap::new(),
        }
    }

    /// Menor custo por força bruta (todas as permutações), respeitando as travas.
    fn brute_force(p: &RouteProblem) -> f64 {
        fn go(p: &RouteProblem, left: &mut Vec<usize>, order: &mut Vec<usize>, best: &mut f64) {
            if left.is_empty() {
                if p.respects_locks(order) {
                    *best = best.min(p.route_cost(order));
                }
                return;
            }
            for i in 0..left.len() {
                let stop = left.remove(i);
                order.push(stop);
                go(p, left, order, best);
                order.pop();
                left.insert(i, stop);
            }
        }
        let mut best = f64::INFINITY;
        go(p, &mut p.stops.clone(), &mut vec![], &mut best);
        best
    }

    #[test]
    fn sem_paradas() {
        let p = problem(vec![vec![0.0, 5.0], vec![5.0, 0.0]], 0, Some(0));
        let s = solve_exact(&p);
        assert!(s.order.is_empty());
        assert_eq!(s.cost, 0.0);
    }

    #[test]
    fn exata_igual_a_forca_bruta() {
        for seed in 1..=20u64 {
            for &end in &[Some(0), None] {
                let p = problem(random_matrix(8, seed), 7, end);
                let s = solve_exact(&p);
                assert!(s.exact);
                assert_eq!(s.order.len(), 7);
                assert!((s.cost - brute_force(&p)).abs() < 1e-9, "seed {seed}");
                assert!((s.cost - p.route_cost(&s.order)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn matriz_assimetrica_escolhe_o_sentido_barato() {
        // 0 → 1 → 2 → 0 é barato; o sentido contrário é caro.
        let m = vec![
            vec![0.0, 10.0, 100.0],
            vec![100.0, 0.0, 10.0],
            vec![10.0, 100.0, 0.0],
        ];
        let s = solve_exact(&problem(m, 2, Some(0)));
        assert_eq!(s.order, vec![1, 2]);
        assert_eq!(s.cost, 30.0);
    }

    #[test]
    fn travas_ficam_na_posicao() {
        for seed in 1..=10u64 {
            let mut p = problem(random_matrix(8, seed), 7, Some(0));
            p.fixed.insert(0, 5);
            p.fixed.insert(4, 2);
            let s = solve_exact(&p);
            assert_eq!(s.order[0], 5);
            assert_eq!(s.order[4], 2);
            assert!((s.cost - brute_force(&p)).abs() < 1e-9, "seed {seed}");

            let h = solve_heuristic(&p, &SolveOptions::default());
            assert!(p.respects_locks(&h.order));
        }
    }

    #[test]
    fn trava_invalida_e_ignorada() {
        let mut p = problem(random_matrix(5, 3), 4, Some(0));
        p.fixed.insert(9, 1); // posição fora da lista
        p.fixed.insert(1, 42); // parada que não existe
        let s = solve_exact(&p);
        assert!((s.cost - brute_force(&problem(random_matrix(5, 3), 4, Some(0)))).abs() < 1e-9);
    }

    #[test]
    fn heuristica_visita_todas_e_melhora_o_vizinho_mais_proximo() {
        for seed in 1..=10u64 {
            let p = problem(random_matrix(11, seed), 10, Some(0));
            let exact = solve_exact(&p);
            let greedy = p.route_cost(&nearest_neighbor(&p));
            let h = solve_heuristic(&p, &SolveOptions::default());
            assert!(!h.exact);
            let mut sorted = h.order.clone();
            sorted.sort_unstable();
            assert_eq!(sorted, p.stops);
            assert!(h.cost >= exact.cost - 1e-9);
            assert!(h.cost <= greedy + 1e-9);
            assert!((h.cost - p.route_cost(&h.order)).abs() < 1e-9);
        }
    }

    #[test]
    fn solve_route_escolhe_o_metodo() {
        let o = SolveOptions::default();
        assert!(solve_route(&problem(random_matrix(11, 1), 10, Some(0)), &o).exact);
        assert!(!solve_route(&problem(random_matrix(16, 1), 15, Some(0)), &o).exact);
    }

    #[test]
    fn chegar_ate_converge() {
        let arrive = 1_800_000_000_000i64;
        // Duração fixa de 1 h: converge na segunda iteração.
        let plan = plan_arrival::<()>(
            arrive,
            |_| {
                Ok(RouteSolution {
                    order: vec![],
                    cost: 3600.0,
                    exact: true,
                })
            },
            3,
            |_| 600.0,
        )
        .unwrap();
        assert!(plan.converged);
        assert_eq!(plan.depart_at_ms, arrive - 4_200_000);
        assert_eq!(plan.iterations, 2);
    }

    #[test]
    fn chegar_ate_para_no_limite() {
        let arrive = 1_800_000_000_000i64;
        let mut cost = 0.0;
        // Cada pedido devolve uma duração maior: nunca estabiliza.
        let plan = plan_arrival::<()>(
            arrive,
            |_| {
                cost += 3600.0;
                Ok(RouteSolution {
                    order: vec![],
                    cost,
                    exact: true,
                })
            },
            3,
            |_| 0.0,
        )
        .unwrap();
        assert!(!plan.converged);
        assert_eq!(plan.iterations, 3);
    }
}
