//! Planejamento completo: matriz → ordem → horários → traçado pelas ruas.
//! Port de `src/lib/server/plan.ts` do site, agora rodando no aparelho.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::coords::LatLng;
use crate::geometry::{GeometryOutcome, GeometryService, RouteLeg};
use crate::matrix::{MatrixError, MatrixResult, MatrixService, NoRoute};
use crate::plan::{dwell_seconds_of, TimeMode};
use crate::solver::{plan_arrival_async, solve_route, RouteProblem, RouteSolution, SolveOptions};
use crate::MAX_STOPS;

const MAX_ARRIVAL_ITERATIONS: usize = 3;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanPoint {
    pub id: String,
    pub lat: f64,
    pub lng: f64,
    /// Permanência na parada, em minutos. Só vale para as paradas.
    #[serde(default)]
    pub dwell_min: Option<f64>,
}

impl PlanPoint {
    fn point(&self) -> LatLng {
        LatLng::new(self.lat, self.lng)
    }

    fn dwell_seconds(&self) -> f64 {
        dwell_seconds_of(self.dwell_min.unwrap_or(0.0))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    pub start: PlanPoint,
    /// Paradas na ordem digitada.
    pub stops: Vec<PlanPoint>,
    /// Ponto final diferente do início, quando houver.
    pub end: Option<PlanPoint>,
    /// `true` = volta ao início (ignora `end`).
    pub round_trip: bool,
    /// Locais travados: id da parada → posição na visita (0 = primeira parada).
    #[serde(default)]
    pub locks: BTreeMap<String, usize>,
    pub mode: TimeMode,
    /// Horário de saída ou de chegada (ms desde 1970, UTC). `None` = agora.
    pub at_ms: Option<i64>,
    /// Direção do carro no início (viagem em andamento), em graus.
    pub heading: Option<f64>,
    /// Soma das pausas para descanso, em segundos. Entra no "Chegar até" e no horário de chegada.
    #[serde(default)]
    pub break_seconds: f64,
    /// Pausas por trecho: índice do trecho (0 = o que chega na primeira parada) → segundos.
    /// Só serve para "Chegar até" uma parada; sem isso vale `break_seconds` no total.
    #[serde(default)]
    pub break_legs: BTreeMap<usize, f64>,
    /// Modo "Chegar até": id da parada cuja chegada deve cair em `at_ms`. Sem ela, vale a chegada ao fim.
    #[serde(default)]
    pub arrive_stop: Option<String>,
    /// Desviar de pedágios (o servidor do site aplica; o cálculo local por distância não distingue).
    #[serde(default)]
    pub avoid_tolls: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSource {
    pub name: String,
    pub label: String,
    pub traffic_aware: bool,
    pub estimated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrivalInfo {
    pub iterations: usize,
    pub converged: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanResponse {
    /// Ids das paradas na melhor ordem.
    pub order: Vec<String>,
    /// Segundos de cada trecho, na sequência início → paradas → fim.
    pub leg_seconds: Vec<f64>,
    /// Só a direção (a permanência vem em `dwell_seconds`).
    pub total_seconds: f64,
    pub dwell_seconds: f64,
    pub break_seconds: f64,
    /// Tempo da ordem digitada, com a mesma matriz.
    pub typed_seconds: f64,
    /// Tempo da melhor ordem sem nenhuma trava (igual a `total_seconds` sem travas).
    pub best_seconds: f64,
    pub exact: bool,
    /// Quantos locais travados foram respeitados.
    pub locked_count: usize,
    pub depart_at_ms: i64,
    pub arrive_at_ms: i64,
    pub source: PlanSource,
    /// Rota pelas ruas, um item por trecho, ou `None` (só as retas entre os pontos).
    pub street_legs: Option<Vec<RouteLeg>>,
    /// Provedor da rota pelas ruas.
    pub street_source: Option<String>,
    /// Tempo total conferido pela rota pelas ruas, quando disponível.
    pub checked_seconds: Option<f64>,
    /// Modo "Chegar até": quantas vezes a matriz foi recalculada e se estabilizou.
    pub arrival: Option<ArrivalInfo>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlanError {
    /// Os locais são válidos, mas não há caminho de carro entre eles.
    NoRoute(NoRoute),
    /// Pedido inválido (por exemplo, paradas demais).
    Invalid(String),
    Failed(String),
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRoute(_) => write!(f, "Não existe caminho de carro entre os locais."),
            Self::Invalid(m) | Self::Failed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for PlanError {}

impl From<MatrixError> for PlanError {
    fn from(e: MatrixError) -> Self {
        match e {
            MatrixError::NoRoute(n) => Self::NoRoute(n),
            MatrixError::Failed(m) => Self::Failed(m),
        }
    }
}

struct Solved {
    solution: RouteSolution,
    matrix: MatrixResult,
    best_seconds: f64,
}

pub struct Planner {
    matrix: Arc<MatrixService>,
    geometry: Arc<dyn GeometryService>,
    now: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl Planner {
    pub fn new(matrix: Arc<MatrixService>, geometry: Arc<dyn GeometryService>) -> Self {
        Self {
            matrix,
            geometry,
            now: Box::new(|| {
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64)
            }),
        }
    }

    pub fn with_clock(mut self, now: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.now = Box::new(now);
        self
    }

    pub async fn plan_route(&self, request: &PlanRequest) -> Result<PlanResponse, PlanError> {
        let stops = &request.stops;
        if stops.len() > MAX_STOPS {
            return Err(PlanError::Invalid(format!("Limite de {MAX_STOPS} paradas.")));
        }

        // Índices: 0 = início, 1..n = paradas, n+1 = fim (se diferente do início).
        let mut nodes: Vec<&PlanPoint> = std::iter::once(&request.start).chain(stops.iter()).collect();
        let end_index = if request.round_trip {
            Some(0)
        } else if let Some(end) = &request.end {
            nodes.push(end);
            Some(nodes.len() - 1)
        } else {
            None
        };
        let points: Vec<LatLng> = nodes.iter().map(|n| n.point()).collect();
        let stop_indexes: Vec<usize> = (1..=stops.len()).collect();

        // Posição travada → índice da parada. Travas inválidas ou repetidas são ignoradas.
        let mut fixed: BTreeMap<usize, usize> = BTreeMap::new();
        for (i, stop) in stops.iter().enumerate() {
            if let Some(&position) = request.locks.get(&stop.id) {
                if position < stops.len() {
                    fixed.entry(position).or_insert(i + 1);
                }
            }
        }

        let options = SolveOptions::default();
        let solve_at = |depart_at_ms: i64| {
            let (points, stop_indexes, fixed, options) = (&points, &stop_indexes, &fixed, &options);
            async move {
                let matrix = self.matrix.get_matrix(points, depart_at_ms).await?;
                let problem = RouteProblem {
                    matrix: matrix.seconds.clone(),
                    start: 0,
                    stops: stop_indexes.clone(),
                    end: end_index,
                    fixed: BTreeMap::new(),
                };
                let best = solve_route(&problem, options);
                let best_seconds = best.cost;
                // Com travas, a melhor ordem livre fica só para comparação.
                let solution = if fixed.is_empty() {
                    best
                } else {
                    solve_route(
                        &RouteProblem {
                            fixed: fixed.clone(),
                            ..problem
                        },
                        options,
                    )
                };
                Ok::<_, MatrixError>(Solved {
                    solution,
                    matrix,
                    best_seconds,
                })
            }
        };

        // Permanência: conta em toda parada, menos na última quando a rota termina nela.
        let dwell_for = |order: &[usize]| -> f64 {
            order
                .iter()
                .enumerate()
                .map(|(i, &node)| {
                    if end_index.is_none() && i == order.len() - 1 {
                        0.0
                    } else {
                        nodes[node].dwell_seconds()
                    }
                })
                .sum()
        };

        // Empate: mantém a ordem digitada, para a lista não mudar sem ganho.
        let typed_respects_locks = fixed
            .iter()
            .all(|(&position, &stop)| stop_indexes[position] == stop);
        let pick_order = |s: &Solved| -> Vec<usize> {
            let problem = RouteProblem {
                matrix: s.matrix.seconds.clone(),
                start: 0,
                stops: stop_indexes.clone(),
                end: end_index,
                fixed: BTreeMap::new(),
            };
            if s.solution.cost >= problem.route_cost(&stop_indexes) && typed_respects_locks {
                stop_indexes.clone()
            } else {
                s.solution.order.clone()
            }
        };

        // "Chegar até" uma parada: o horário vale para a chegada nela, e o resto da rota segue depois.
        let anchor_node = request
            .arrive_stop
            .as_ref()
            .and_then(|id| stops.iter().position(|st| &st.id == id))
            .map(|i| i + 1);
        let seconds_to_anchor = |s: &Solved, anchor: usize| -> f64 {
            let order = pick_order(s);
            let Some(position) = order.iter().position(|&node| node == anchor) else {
                return 0.0;
            };
            let mut sequence = vec![0];
            sequence.extend(&order);
            sequence.extend(end_index);
            let mut seconds = 0.0;
            for (leg, w) in sequence.windows(2).take(position + 1).enumerate() {
                seconds += s.matrix.seconds[w[0]][w[1]];
                seconds += request
                    .break_legs
                    .get(&leg)
                    .copied()
                    .filter(|b| b.is_finite())
                    .unwrap_or(0.0)
                    .max(0.0);
            }
            // Permanência nas paradas anteriores à escolhida.
            seconds += order[..position]
                .iter()
                .map(|&node| nodes[node].dwell_seconds())
                .sum::<f64>();
            seconds
        };

        let extra_break_seconds = if request.break_seconds.is_finite() {
            request.break_seconds.max(0.0)
        } else {
            0.0
        };
        let at_ms = request.at_ms.unwrap_or_else(|| (self.now)());
        let (depart_at_ms, solved, arrival) =
            match request.mode {
                TimeMode::Arrive => {
                    let plan = plan_arrival_async(at_ms, solve_at, MAX_ARRIVAL_ITERATIONS, |s: &Solved| {
                        match anchor_node {
                            Some(anchor) => seconds_to_anchor(s, anchor),
                            None => s.solution.cost + dwell_for(&s.solution.order) + extra_break_seconds,
                        }
                    })
                    .await?;
                    let info = ArrivalInfo {
                        iterations: plan.iterations,
                        converged: plan.converged,
                    };
                    (plan.depart_at_ms, plan.solved, Some(info))
                }
                TimeMode::Depart => (at_ms, solve_at(at_ms).await?, None),
            };

        let Solved {
            solution,
            matrix,
            best_seconds,
        } = solved;
        let problem = RouteProblem {
            matrix: matrix.seconds.clone(),
            start: 0,
            stops: stop_indexes.clone(),
            end: end_index,
            fixed: BTreeMap::new(),
        };
        let typed_seconds = problem.route_cost(&stop_indexes);
        let order = if solution.cost >= typed_seconds && typed_respects_locks {
            stop_indexes.clone()
        } else {
            solution.order.clone()
        };

        let mut sequence = vec![0];
        sequence.extend(&order);
        sequence.extend(end_index);
        let leg_seconds: Vec<f64> = sequence.windows(2).map(|w| matrix.seconds[w[0]][w[1]]).collect();
        let total_seconds: f64 = leg_seconds.iter().sum();
        let dwell_seconds = dwell_for(&order);
        let break_seconds = extra_break_seconds;

        let route = if sequence.len() >= 2 {
            let pts: Vec<LatLng> = sequence.iter().map(|&i| points[i]).collect();
            self.geometry.get_route(&pts, depart_at_ms, request.heading).await
        } else {
            GeometryOutcome::Unavailable
        };
        // A rota pelas ruas confirma (ou nega) que dá para ir de carro, sem balsa.
        let geometry = match route {
            GeometryOutcome::NoRoute => return Err(PlanError::NoRoute(NoRoute { from: None, to: None })),
            GeometryOutcome::Route(g) => Some(g),
            GeometryOutcome::Unavailable => None,
        };

        Ok(PlanResponse {
            order: order.iter().map(|&i| nodes[i].id.clone()).collect(),
            leg_seconds,
            total_seconds,
            dwell_seconds,
            break_seconds,
            typed_seconds,
            best_seconds,
            exact: solution.exact,
            locked_count: fixed.len(),
            depart_at_ms,
            arrive_at_ms: depart_at_ms
                + ((total_seconds + dwell_seconds + break_seconds) * 1000.0).round() as i64,
            source: PlanSource {
                name: matrix.source,
                label: matrix.label,
                traffic_aware: matrix.traffic_aware,
                estimated: matrix.estimated,
            },
            checked_seconds: geometry.as_ref().map(|g| g.seconds),
            street_source: geometry.as_ref().map(|g| g.source.clone()),
            street_legs: geometry.map(|g| g.legs),
            arrival,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryCache;
    use crate::geometry::{NoGeometry, RouteGeometry};
    use crate::matrix::{CellBlock, MatrixProvider};
    use crate::resilience::{Attempt, Policy};
    use async_trait::async_trait;
    use std::time::Duration;

    /// Tempo = diferença de latitude × 1000 (os pontos ficam numa linha).
    struct LineProvider;

    #[async_trait]
    impl MatrixProvider for LineProvider {
        fn name(&self) -> &str {
            "linha"
        }
        fn traffic_aware(&self) -> bool {
            false
        }
        fn label(&self) -> &str {
            "linha"
        }
        async fn get_cells(&self, o: &[LatLng], d: &[LatLng], _: i64) -> Result<CellBlock, Attempt<NoRoute>> {
            let seconds = o
                .iter()
                .map(|a| d.iter().map(|b| (a.lat - b.lat).abs() * 1000.0).collect())
                .collect();
            Ok(CellBlock {
                seconds,
                meters: None,
            })
        }
    }

    struct Geo(GeometryOutcome);

    #[async_trait]
    impl GeometryService for Geo {
        async fn get_route(&self, _: &[LatLng], _: i64, _: Option<f64>) -> GeometryOutcome {
            self.0.clone()
        }
    }

    fn planner(geometry: Arc<dyn GeometryService>) -> Planner {
        let matrix = MatrixService::new(vec![Arc::new(LineProvider)], Arc::new(MemoryCache::new(100)))
            .with_policy(Policy {
                timeout: Duration::from_secs(1),
                retries: 0,
            });
        Planner::new(Arc::new(matrix), geometry).with_clock(|| 1_790_000_000_000)
    }

    fn p(id: &str, lat: f64) -> PlanPoint {
        PlanPoint {
            id: id.into(),
            lat,
            lng: 0.0,
            dwell_min: None,
        }
    }

    fn request(stops: Vec<PlanPoint>) -> PlanRequest {
        PlanRequest {
            start: p("S", 0.0),
            stops,
            end: None,
            round_trip: true,
            locks: BTreeMap::new(),
            mode: TimeMode::Depart,
            at_ms: Some(1_800_000_000_000),
            heading: None,
            break_seconds: 0.0,
            break_legs: BTreeMap::new(),
            arrive_stop: None,
            avoid_tolls: false,
        }
    }

    #[tokio::test]
    async fn escolhe_a_melhor_ordem_e_compara_com_a_digitada() {
        let r = planner(Arc::new(NoGeometry))
            .plan_route(&request(vec![p("a", 9.0), p("b", 1.0), p("c", 5.0)]))
            .await
            .unwrap();
        assert_eq!(r.order, ["b", "c", "a"]);
        assert_eq!(r.total_seconds, 18_000.0);
        assert_eq!(r.typed_seconds, 26_000.0);
        assert_eq!(r.best_seconds, 18_000.0);
        assert!(r.exact);
        assert_eq!(r.leg_seconds, vec![1000.0, 4000.0, 4000.0, 9000.0]);
        assert_eq!(r.depart_at_ms, 1_800_000_000_000);
        assert_eq!(r.arrive_at_ms, 1_800_000_000_000 + 18_000_000);
        assert_eq!(r.source.name, "linha");
        assert_eq!(r.street_legs, None);
    }

    #[tokio::test]
    async fn empate_mantem_a_ordem_digitada() {
        let r = planner(Arc::new(NoGeometry))
            .plan_route(&request(vec![p("a", 1.0), p("b", 2.0)]))
            .await
            .unwrap();
        assert_eq!(r.order, ["a", "b"]);
    }

    #[tokio::test]
    async fn sem_fim_a_permanencia_da_ultima_nao_conta() {
        let mut req = request(vec![
            PlanPoint {
                dwell_min: Some(10.0),
                ..p("a", 1.0)
            },
            PlanPoint {
                dwell_min: Some(30.0),
                ..p("b", 2.0)
            },
        ]);
        req.round_trip = false;
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.order, ["a", "b"]);
        assert_eq!(r.dwell_seconds, 600.0);
        req.round_trip = true;
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.dwell_seconds, 2400.0);
    }

    #[tokio::test]
    async fn travas_ficam_e_a_melhor_ordem_livre_e_guardada() {
        let mut req = request(vec![p("a", 9.0), p("b", 1.0), p("c", 5.0)]);
        // Travar "c" na frente e "a" no fim força a ordem c, b, a (a pior numa linha reta).
        req.locks.insert("c".into(), 0);
        req.locks.insert("a".into(), 2);
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.order, ["c", "b", "a"]);
        assert_eq!(r.locked_count, 2);
        assert_eq!(r.best_seconds, 18_000.0);
        assert_eq!(r.total_seconds, 26_000.0);
    }

    #[tokio::test]
    async fn chegar_ate_calcula_a_saida() {
        let mut req = request(vec![p("a", 1.0)]);
        req.mode = TimeMode::Arrive;
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.arrive_at_ms, 1_800_000_000_000);
        assert_eq!(r.depart_at_ms, 1_800_000_000_000 - 2_000_000);
        assert!(r.arrival.is_some_and(|a| a.converged));
    }

    #[tokio::test]
    async fn pausas_entram_no_chegar_ate_e_na_chegada() {
        let mut req = request(vec![p("a", 1.0)]);
        req.break_seconds = 900.0; // uma pausa de 15 min
        let depart = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(depart.break_seconds, 900.0);
        assert_eq!(depart.arrive_at_ms, depart.depart_at_ms + 2_000_000 + 900_000);

        req.mode = TimeMode::Arrive;
        let arrive = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(arrive.arrive_at_ms, 1_800_000_000_000);
        assert_eq!(arrive.depart_at_ms, 1_800_000_000_000 - 2_000_000 - 900_000);
        // Valor inválido não derruba o cálculo.
        req.break_seconds = f64::NAN;
        assert!(planner(Arc::new(NoGeometry)).plan_route(&req).await.is_ok());
    }

    #[tokio::test]
    async fn chegar_ate_uma_parada_conta_so_ate_ela() {
        // Linha: S(0) → a(1) → b(3) → volta. Trechos: 1000 s, 2000 s, 3000 s.
        let mut req = request(vec![p("a", 1.0), p("b", 3.0)]);
        req.mode = TimeMode::Arrive;
        req.arrive_stop = Some("a".into());
        req.stops[0].dwell_min = Some(10.0);
        req.stops[1].dwell_min = Some(30.0);
        req.break_legs = BTreeMap::from([(0, 300.0), (1, 600.0)]);
        req.break_seconds = 900.0;
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.order, ["a", "b"]);
        // Até a chegada em "a": só o primeiro trecho e a pausa dele (a permanência em "a" vem depois).
        assert_eq!(r.depart_at_ms, 1_800_000_000_000 - (1_000 + 300) * 1000);

        // Com a chegada em "b": os dois primeiros trechos, as duas pausas e a permanência em "a".
        req.arrive_stop = Some("b".into());
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(
            r.depart_at_ms,
            1_800_000_000_000 - (1_000 + 300 + 2_000 + 600 + 600) * 1000
        );

        // Parada que não existe: vale a chegada ao fim da rota.
        req.arrive_stop = Some("x".into());
        let fim = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(fim.arrive_at_ms, 1_800_000_000_000);
    }

    #[tokio::test]
    async fn sem_hora_usa_agora() {
        let mut req = request(vec![p("a", 1.0)]);
        req.at_ms = None;
        let r = planner(Arc::new(NoGeometry)).plan_route(&req).await.unwrap();
        assert_eq!(r.depart_at_ms, 1_790_000_000_000);
    }

    #[tokio::test]
    async fn traçado_confere_e_sem_caminho_recusa() {
        let geometry = RouteGeometry {
            legs: vec![],
            seconds: 123.0,
            meters: 456.0,
            source: "TomTom".into(),
        };
        let r = planner(Arc::new(Geo(GeometryOutcome::Route(geometry))))
            .plan_route(&request(vec![p("a", 1.0)]))
            .await
            .unwrap();
        assert_eq!(r.checked_seconds, Some(123.0));
        assert_eq!(r.street_source.as_deref(), Some("TomTom"));

        let err = planner(Arc::new(Geo(GeometryOutcome::NoRoute)))
            .plan_route(&request(vec![p("a", 1.0)]))
            .await
            .unwrap_err();
        assert!(matches!(err, PlanError::NoRoute(_)));
    }

    #[tokio::test]
    async fn recusa_mais_de_20_paradas() {
        let stops = (0..21).map(|i| p(&format!("s{i}"), f64::from(i))).collect();
        let err = planner(Arc::new(NoGeometry))
            .plan_route(&request(stops))
            .await
            .unwrap_err();
        assert!(matches!(err, PlanError::Invalid(_)));
    }
}
