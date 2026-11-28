//! Ações de saída: links para Google Maps, Waze e Apple Maps.
//! Port de `src/lib/export.ts` do site. O texto da rota ("Copiar rota") fica na
//! interface, porque depende dos textos de cada idioma.

use serde::Serialize;
use url::form_urlencoded;

use crate::coords::LatLng;

fn coord(p: LatLng) -> String {
    format!("{:.6},{:.6}", p.lat, p.lng)
}

/// Limite de paradas intermediárias por link do Google Maps: 9 em geral e 3
/// nos navegadores de celular (documentação do Google Maps URLs).
pub const GOOGLE_WAYPOINTS_DESKTOP: usize = 9;
pub const GOOGLE_WAYPOINTS_MOBILE: usize = 3;

/// Links "Abrir no Google Maps" na ordem otimizada. Quando há mais paradas do
/// que o limite, a rota é dividida em vários links encadeados: o destino de um
/// é a origem do próximo.
pub fn google_maps_links(sequence: &[LatLng], max_waypoints: usize) -> Vec<String> {
    if sequence.len() < 2 {
        return Vec::new();
    }
    // Cada link cobre origem + até `max_waypoints` paradas + destino.
    let step = max_waypoints.max(1) + 1;
    let mut links = Vec::new();
    let mut from = 0;
    while from < sequence.len() - 1 {
        let to = (from + step).min(sequence.len() - 1);
        let mut query = form_urlencoded::Serializer::new(String::new());
        query
            .append_pair("api", "1")
            .append_pair("origin", &coord(sequence[from]))
            .append_pair("destination", &coord(sequence[to]))
            .append_pair("travelmode", "driving");
        let waypoints: Vec<String> = sequence[from + 1..to].iter().map(|p| coord(*p)).collect();
        // "|" vai como %7C e "," como %2C, como a documentação pede.
        if !waypoints.is_empty() {
            query.append_pair("waypoints", &waypoints.join("|"));
        }
        links.push(format!("https://www.google.com/maps/dir/?{}", query.finish()));
        from += step;
    }
    links
}

/// O Waze aceita um destino por link.
pub fn waze_link(place: LatLng) -> String {
    format!("https://waze.com/ul?ll={}&navigate=yes", coord(place))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NavigationApp {
    pub id: &'static str,
    pub name: &'static str,
    pub href: String,
}

/// Navegação de carro até um ponto, a partir de onde o aparelho está, em cada app.
/// - Google Maps: `dir/?api=1&destination=…&travelmode=driving&dir_action=navigate`.
/// - Waze: `ul?ll=…&navigate=yes`.
/// - Apple Maps: `?daddr=…&dirflg=d` (abre o app no iPhone e no Mac; nos outros, o site).
pub fn navigation_links(point: LatLng) -> Vec<NavigationApp> {
    let ll = coord(point);
    let mut query = form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("api", "1")
        .append_pair("destination", &ll)
        .append_pair("travelmode", "driving")
        .append_pair("dir_action", "navigate");
    vec![
        NavigationApp {
            id: "google",
            name: "Google Maps",
            href: format!("https://www.google.com/maps/dir/?{}", query.finish()),
        },
        NavigationApp {
            id: "waze",
            name: "Waze",
            href: waze_link(point),
        },
        NavigationApp {
            id: "apple",
            name: "Apple Maps",
            href: format!("https://maps.apple.com/?daddr={ll}&dirflg=d"),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use url::Url;

    const B: LatLng = LatLng::new(38.661328, -9.075855);
    const CC: LatLng = LatLng::new(38.642175, -9.231557);
    const BE: LatLng = LatLng::new(38.69675, -9.21472);
    const PN: LatLng = LatLng::new(38.77389, -9.094167);

    fn params(link: &str) -> HashMap<String, String> {
        Url::parse(link)
            .unwrap()
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect()
    }

    fn waypoints(link: &str) -> usize {
        params(link)
            .get("waypoints")
            .map_or(0, |w| w.split('|').filter(|s| !s.is_empty()).count())
    }

    fn point(i: usize) -> LatLng {
        LatLng::new(38.0 + i as f64 * 0.01, -9.0 - i as f64 * 0.01)
    }

    #[test]
    fn google_origem_destino_e_paradas_na_ordem() {
        let links = google_maps_links(&[B, CC, BE, PN, B], GOOGLE_WAYPOINTS_DESKTOP);
        let url = Url::parse(&links[0]).unwrap();
        assert_eq!(
            format!("{}{}", url.origin().ascii_serialization(), url.path()),
            "https://www.google.com/maps/dir/"
        );
        let p = params(&links[0]);
        assert_eq!(p["api"], "1");
        assert_eq!(p["travelmode"], "driving");
        assert_eq!(p["origin"], "38.661328,-9.075855");
        assert_eq!(p["destination"], "38.661328,-9.075855");
        assert_eq!(
            p["waypoints"],
            "38.642175,-9.231557|38.696750,-9.214720|38.773890,-9.094167"
        );
        assert!(links[0].contains("%7C"));
    }

    #[test]
    fn divide_em_links_encadeados() {
        // Início + 20 paradas + volta = 22 pontos.
        let sequence: Vec<_> = (0..22).map(point).collect();
        let links = google_maps_links(&sequence, GOOGLE_WAYPOINTS_DESKTOP);
        assert_eq!(links.len(), 3);
        let parts: Vec<_> = links.iter().map(|l| params(l)).collect();
        assert!(links.iter().all(|l| waypoints(l) <= 9));
        // O destino de um link é a origem do próximo, e nada se perde.
        assert_eq!(parts[0]["destination"], parts[1]["origin"]);
        assert_eq!(parts[1]["destination"], parts[2]["origin"]);
        assert_eq!(parts[2]["destination"], "38.210000,-9.210000");
        let visited: usize = links.iter().map(|l| 1 + waypoints(l)).sum::<usize>() + 1;
        assert_eq!(visited, 22);
        assert!(links.iter().all(|l| l.len() <= 2048));
    }

    #[test]
    fn no_celular_o_limite_e_3() {
        let sequence: Vec<_> = (0..10).map(point).collect();
        let links = google_maps_links(&sequence, GOOGLE_WAYPOINTS_MOBILE);
        assert_eq!(links.len(), 3);
        assert!(links.iter().all(|l| waypoints(l) <= 3));
    }

    #[test]
    fn sem_destino_nao_ha_link_e_com_dois_pontos_nao_ha_paradas() {
        assert!(google_maps_links(&[B], 9).is_empty());
        let links = google_maps_links(&[B, BE], 9);
        assert!(!params(&links[0]).contains_key("waypoints"));
    }

    #[test]
    fn waze_e_navegacao() {
        assert_eq!(
            waze_link(BE),
            "https://waze.com/ul?ll=38.696750,-9.214720&navigate=yes"
        );
        let apps = navigation_links(BE);
        assert_eq!(
            apps.iter().map(|a| a.id).collect::<Vec<_>>(),
            ["google", "waze", "apple"]
        );
        let g = params(&apps[0].href);
        assert_eq!(g.len(), 4);
        assert_eq!(g["destination"], "38.696750,-9.214720");
        assert_eq!(g["travelmode"], "driving");
        assert_eq!(g["dir_action"], "navigate");
        assert_eq!(apps[1].href, waze_link(BE));
        assert_eq!(
            apps[2].href,
            "https://maps.apple.com/?daddr=38.696750,-9.214720&dirflg=d"
        );
    }
}
