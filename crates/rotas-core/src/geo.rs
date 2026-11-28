//! Distâncias em linha reta e a estimativa de tempo do último recurso.
//! Port de `src/lib/geo.ts` do site.

use crate::coords::LatLng;

const EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Distância em linha reta (haversine), em metros.
pub fn haversine_meters(a: LatLng, b: LatLng) -> f64 {
    let rad = std::f64::consts::PI / 180.0;
    let d_lat = (b.lat - a.lat) * rad;
    let d_lng = (b.lng - a.lng) * rad;
    let h =
        (d_lat / 2.0).sin().powi(2) + (a.lat * rad).cos() * (b.lat * rad).cos() * (d_lng / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

/// Velocidade média presumida (km/h) para um percurso de `road_km` pelas ruas: a cidade
/// é lenta, e quanto mais longe, mais o caminho usa avenidas e estradas. Trechos de ponta
/// a ponta entre pontos da tabela são interpolados. (O site usa 35 km/h fixos, o que dava
/// quase o dobro do tempo real em viagens de estrada.)
pub fn estimated_speed_kmh(road_km: f64) -> f64 {
    const TABLE: [(f64, f64); 8] = [
        (0.0, 22.0),
        (2.0, 26.0),
        (5.0, 32.0),
        (10.0, 42.0),
        (20.0, 55.0),
        (40.0, 70.0),
        (100.0, 85.0),
        (300.0, 95.0),
    ];
    if road_km <= TABLE[0].0 {
        return TABLE[0].1;
    }
    for pair in TABLE.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if road_km <= x1 {
            return y0 + (y1 - y0) * (road_km - x0) / (x1 - x0);
        }
    }
    TABLE[TABLE.len() - 1].1
}

/// Último recurso da cadeia de provedores: tempo estimado por distância
/// (haversine × 1.4 e a velocidade média de `estimated_speed_kmh`).
/// Sempre deve ser rotulado como estimativa.
pub fn estimate_seconds(a: LatLng, b: LatLng) -> f64 {
    let road_meters = haversine_meters(a, b) * 1.4;
    let meters_per_second = estimated_speed_kmh(road_meters / 1000.0) / 3.6;
    js_round(road_meters / meters_per_second)
}

/// `Math.round` do JavaScript: o meio vai para cima (diferente do `round` do Rust em negativos).
pub fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distancia_conhecida() {
        // Lisboa (Praça do Comércio) → Belém: cerca de 5.3 km em linha reta.
        let d = haversine_meters(LatLng::new(38.7075, -9.1364), LatLng::new(38.6979, -9.2064));
        assert!((6_000.0..6_500.0).contains(&d), "{d}");
        assert_eq!(
            haversine_meters(LatLng::new(1.0, 1.0), LatLng::new(1.0, 1.0)),
            0.0
        );
    }

    #[test]
    fn estimativa_usa_1_4_e_velocidade_que_cresce_com_a_distancia() {
        // 1 grau de latitude ≈ 111.2 km → × 1.4 ≈ 155.7 km pelas ruas, a ~89 km/h ≈ 6 300 s.
        let s = estimate_seconds(LatLng::new(0.0, 0.0), LatLng::new(1.0, 0.0));
        assert!((6_100.0..6_500.0).contains(&s), "{s}");
        // 7 km em linha reta (≈ 9.8 km pelas ruas) a cerca de 41 km/h ≈ 14 min.
        let urban = estimate_seconds(LatLng::new(0.0, 0.0), LatLng::new(0.063, 0.0));
        assert!((780.0..900.0).contains(&urban), "{urban}");
    }

    #[test]
    fn velocidade_estimada_interpola_e_nunca_diminui_com_a_distancia() {
        assert_eq!(estimated_speed_kmh(0.0), 22.0);
        assert_eq!(estimated_speed_kmh(5.0), 32.0);
        assert_eq!(estimated_speed_kmh(7.5), 37.0);
        assert_eq!(estimated_speed_kmh(1_000.0), 95.0);
        let mut last = 0.0;
        for km in 0..400 {
            let v = estimated_speed_kmh(f64::from(km));
            assert!(v >= last, "{km}: {v} < {last}");
            last = v;
        }
    }
}
