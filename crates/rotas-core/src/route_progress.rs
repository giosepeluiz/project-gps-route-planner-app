//! Onde o carro está sobre a linha da rota: projeção no trecho mais próximo,
//! quanto falta, direção da via e o pedaço da linha que ainda falta percorrer.
//! Port de `src/lib/route-progress.ts` do site. Pontos em `[lng, lat]`, como no mapa.

use serde::{Deserialize, Serialize};

const EARTH_RADIUS_M: f64 = 6_371_008.8;
const RAD: f64 = std::f64::consts::PI / 180.0;

pub type LngLat = [f64; 2];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Projection {
    /// Ponto mais próximo sobre a linha.
    pub point: LngLat,
    /// Índice do segmento (entre `line[index]` e `line[index + 1]`).
    pub index: usize,
    /// Distância do ponto até a linha, em metros.
    pub distance_m: f64,
    /// Metros percorridos desde o começo da linha até o ponto projetado.
    pub along_m: f64,
    /// Comprimento total da linha, em metros.
    pub length_m: f64,
    /// Direção da via no ponto projetado (graus a partir do norte, sentido horário).
    pub bearing: f64,
    /// O carro anda no sentido contrário ao da linha nesse ponto (só com direção).
    pub against: bool,
}

/// Distância entre dois pontos `[lng, lat]`, em metros (haversine).
pub fn distance_m(a: LngLat, b: LngLat) -> f64 {
    let d_lat = (b[1] - a[1]) * RAD;
    let d_lng = (b[0] - a[0]) * RAD;
    let h =
        (d_lat / 2.0).sin().powi(2) + (a[1] * RAD).cos() * (b[1] * RAD).cos() * (d_lng / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

/// Direção de `a` para `b`, em graus de 0 a 360 (0 = norte, 90 = leste).
pub fn bearing_deg(a: LngLat, b: LngLat) -> f64 {
    let phi1 = a[1] * RAD;
    let phi2 = b[1] * RAD;
    let d_lambda = (b[0] - a[0]) * RAD;
    let y = d_lambda.sin() * phi2.cos();
    let x = phi1.cos() * phi2.sin() - phi1.sin() * phi2.cos() * d_lambda.cos();
    (y.atan2(x) / RAD + 360.0) % 360.0
}

/// Menor diferença entre dois ângulos, com sinal (de -180 a 180).
pub fn angle_delta(from: f64, to: f64) -> f64 {
    ((((to - from) % 360.0) + 540.0) % 360.0) - 180.0
}

/// Interpola dois ângulos pelo caminho mais curto.
pub fn lerp_angle(from: f64, to: f64, t: f64) -> f64 {
    (from + angle_delta(from, to) * t + 360.0) % 360.0
}

/// Com a direção do carro, um trecho da linha no sentido contrário (a mesma
/// rua na volta, depois de uma rotunda) só ganha se estiver bem mais perto: o
/// carro não "gruda" na mão errada da via.
const AGAINST_PENALTY_M: f64 = 40.0;

fn is_against(segment: f64, heading: f64) -> bool {
    angle_delta(segment, heading).abs() > 110.0
}

/// Projeta o ponto na linha. Usa uma projeção plana local (precisa para as
/// distâncias de uma via), bem mais leve que geodésia a cada leitura.
pub fn project_on_line(point: LngLat, line: &[LngLat], heading: Option<f64>) -> Option<Projection> {
    project_on_line_in(point, line, heading, None)
}

/// Como `project_on_line`, mas só considera os trechos da linha que cruzam a janela
/// `(de, até)` em metros desde o começo. Serve para o carro não "pular" para outra
/// parte da rota que passa perto (a mesma rua na volta, uma alça) quando o GPS oscila.
pub fn project_on_line_in(
    point: LngLat,
    line: &[LngLat],
    heading: Option<f64>,
    window: Option<(f64, f64)>,
) -> Option<Projection> {
    if line.len() < 2 {
        return None;
    }
    let cos_lat = (point[1] * RAD).cos();
    let to_xy = |p: LngLat| -> (f64, f64) {
        (
            (p[0] - point[0]) * RAD * EARTH_RADIUS_M * cos_lat,
            (p[1] - point[1]) * RAD * EARTH_RADIUS_M,
        )
    };

    // (índice, t, dist², pontuação)
    let mut best: Option<(usize, f64, f64, f64)> = None;
    let mut segment_lengths = Vec::with_capacity(line.len() - 1);
    let mut walked = 0.0;
    for i in 0..line.len() - 1 {
        let (ax, ay) = to_xy(line[i]);
        let (bx, by) = to_xy(line[i + 1]);
        let (dx, dy) = (bx - ax, by - ay);
        let len2 = dx * dx + dy * dy;
        segment_lengths.push(len2.sqrt());
        let (seg_start, seg_end) = (walked, walked + len2.sqrt());
        walked = seg_end;
        if let Some((from, to)) = window {
            if seg_end < from || seg_start > to {
                continue;
            }
        }
        // O ponto está na origem: projeção de (0,0) sobre o segmento a→b.
        let t = if len2 == 0.0 {
            0.0
        } else {
            (-(ax * dx + ay * dy) / len2).clamp(0.0, 1.0)
        };
        let (px, py) = (ax + dx * t, ay + dy * t);
        let dist2 = px * px + py * py;
        let against = heading.is_some_and(|h| len2 > 0.0 && is_against(bearing_deg(line[i], line[i + 1]), h));
        let score = dist2.sqrt() + if against { AGAINST_PENALTY_M } else { 0.0 };
        if best.is_none_or(|(_, _, _, s)| score < s) {
            best = Some((i, t, dist2, score));
        }
    }
    let (index, t, dist2, _) = best?;

    let (a, b) = (line[index], line[index + 1]);
    let projected = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let before: f64 = segment_lengths[..index].iter().sum();
    // Segmento sem comprimento (pontos repetidos) não tem direção: usa o próximo que tiver.
    let bearing = segment_bearing(line, index);
    Some(Projection {
        point: projected,
        index,
        distance_m: dist2.sqrt(),
        along_m: before + segment_lengths[index] * t,
        length_m: segment_lengths.iter().sum(),
        bearing,
        against: heading.is_some_and(|h| is_against(bearing, h)),
    })
}

fn segment_bearing(line: &[LngLat], index: usize) -> f64 {
    for i in index..line.len() - 1 {
        if line[i] != line[i + 1] {
            return bearing_deg(line[i], line[i + 1]);
        }
    }
    for i in (1..=index).rev() {
        if line[i] != line[i - 1] {
            return bearing_deg(line[i - 1], line[i]);
        }
    }
    0.0
}

/// O que ainda falta da linha, começando no ponto projetado.
pub fn remaining_line(line: &[LngLat], projection: &Projection) -> Vec<LngLat> {
    std::iter::once(projection.point)
        .chain(line[projection.index + 1..].iter().copied())
        .collect()
}

/// Fração do trecho que ainda falta (0 a 1), pelo comprimento da linha. Serve
/// para descontar o tempo e a distância do trecho conforme o carro avança.
pub fn remaining_fraction(projection: &Projection) -> f64 {
    if projection.length_m <= 0.0 {
        return 0.0;
    }
    (1.0 - projection.along_m / projection.length_m).clamp(0.0, 1.0)
}

/// Projeção do ponto que está a `along_m` metros do começo da linha (limitado ao comprimento).
/// Mantém a distância e a direção de `like`, para trocar só onde o carro aparece.
pub fn projection_at(line: &[LngLat], along_m: f64, like: &Projection) -> Projection {
    let target = along_m.clamp(0.0, like.length_m);
    let mut walked = 0.0;
    for i in 0..line.len().saturating_sub(1) {
        let len = distance_m(line[i], line[i + 1]);
        if walked + len >= target || i + 2 == line.len() {
            let t = if len > 0.0 {
                ((target - walked) / len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (line[i], line[i + 1]);
            return Projection {
                point: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t],
                index: i,
                along_m: target,
                bearing: segment_bearing(line, i),
                ..like.clone()
            };
        }
        walked += len;
    }
    like.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janela_ignora_o_trecho_de_volta_que_passa_perto() {
        let line = round_trip();
        let point = [-9.13997, 38.705];
        // Sem janela vale o mais perto; com a janela da ida (0 a 600 m), fica na ida.
        let ida = project_on_line_in(point, &line, None, Some((0.0, 600.0))).unwrap();
        assert_eq!(ida.index, 0);
        // Janela só da volta: escolhe o trecho de volta.
        let volta = project_on_line_in(point, &line, None, Some((1_200.0, 2_300.0))).unwrap();
        assert_eq!(volta.index, 2);
        // Janela sem nenhum trecho: nada.
        assert!(project_on_line_in(point, &line, None, Some((9_000.0, 9_500.0))).is_none());
    }

    #[test]
    fn ponto_a_uma_distancia_do_comeco() {
        let line = vec![[-9.15, 38.7], [-9.1373, 38.7], [-9.1373, 38.709]];
        let p = project_on_line([-9.14, 38.7], &line, None).unwrap();
        let back = projection_at(&line, p.along_m, &p);
        assert!(distance_m(back.point, p.point) < 1.0);
        assert_eq!(back.index, p.index);
        let end = projection_at(&line, 1e9, &p);
        assert_eq!(end.point, line[2]);
    }

    /// Uma via reta para leste, ~1.1 km, e depois para norte.
    fn line() -> Vec<LngLat> {
        vec![[-9.15, 38.7], [-9.1373, 38.7], [-9.1373, 38.709]]
    }

    #[test]
    fn projeta_a_posicao_na_via_mede_o_desvio_e_o_que_falta() {
        let line = line();
        let p = project_on_line([-9.14, 38.7003], &line, None).unwrap();
        assert_eq!(p.index, 0);
        assert!((p.point[1] - 38.7).abs() < 1e-6);
        assert!(p.distance_m > 25.0 && p.distance_m < 40.0, "{}", p.distance_m);
        assert_eq!(p.bearing.round(), 90.0);
        let fraction = remaining_fraction(&p);
        assert!(fraction > 0.5 && fraction < 0.7, "{fraction}");
        let rest = remaining_line(&line, &p);
        assert_eq!(rest[0], p.point);
        assert_eq!(rest.len(), 3);
    }

    #[test]
    fn no_segundo_segmento_a_direcao_e_para_norte() {
        let line = line();
        let p = project_on_line([-9.1373, 38.705], &line, None).unwrap();
        assert_eq!(p.index, 1);
        assert_eq!(p.bearing.round(), 0.0);
        assert_eq!(remaining_line(&line, &p).len(), 2);
    }

    #[test]
    fn angulos() {
        assert_eq!(bearing_deg([0.0, 0.0], [0.0, 1.0]).round(), 0.0);
        assert_eq!(bearing_deg([0.0, 0.0], [-1.0, 0.0]).round(), 270.0);
        assert_eq!(angle_delta(350.0, 10.0), 20.0);
        assert_eq!(angle_delta(10.0, 350.0), -20.0);
        assert!(
            lerp_angle(350.0, 10.0, 0.5).abs() < 1e-6 || (lerp_angle(350.0, 10.0, 0.5) - 360.0).abs() < 1e-6
        );
    }

    #[test]
    fn linha_curta_ou_sem_comprimento() {
        assert_eq!(project_on_line([0.0, 0.0], &[[0.0, 0.0]], None), None);
        let same = [[1.0, 1.0], [1.0, 1.0]];
        let p = project_on_line([1.0, 1.0], &same, None).unwrap();
        assert_eq!((p.bearing, p.length_m), (0.0, 0.0));
        assert_eq!(remaining_fraction(&p), 0.0);
        assert!((distance_m([0.0, 0.0], [0.0, 1.0]) - 111_195.0).abs() < 100.0);
    }

    // Ida para o norte e volta para o sul pela mesma rua, quase no mesmo lugar.
    fn there() -> Vec<LngLat> {
        vec![[-9.14, 38.7], [-9.14, 38.71]]
    }

    fn round_trip() -> Vec<LngLat> {
        let mut l = there();
        l.extend([[-9.13995, 38.71], [-9.13995, 38.7]]);
        l
    }

    #[test]
    fn mao_da_via_gruda_no_sentido_certo() {
        let line = round_trip();
        let point = [-9.13997, 38.705];
        assert_eq!(project_on_line(point, &line, Some(0.0)).unwrap().index, 0);
        let south = project_on_line(point, &line, Some(180.0)).unwrap();
        assert_eq!(south.index, 2);
        assert!(!south.against);
    }

    #[test]
    fn marca_quando_o_carro_anda_contra_a_linha() {
        assert!(
            project_on_line([-9.14, 38.705], &there(), Some(180.0))
                .unwrap()
                .against
        );
        assert!(!project_on_line([-9.14, 38.705], &there(), None).unwrap().against);
    }
}
