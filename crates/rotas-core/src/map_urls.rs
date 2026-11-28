//! Leitura de links de serviços de mapas, sem rede.
//!
//! Port de `src/lib/map-urls.ts` do site (0.8.2): Google Maps, Waze, Apple
//! Maps, OpenStreetMap, Bing, HERE, Yandex, Organic Maps, TomTom, `geo:` e os
//! links do conversor de coordenadas.

use std::sync::LazyLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use url::Url;

use crate::coords::{parse_coordinates, re, LatLng};

/// Domínios do conversor de coordenadas (links dele também são entradas válidas).
pub const SITE_HOSTS: [&str; 2] = ["coordenadas.arqueirover.de", "www.coordenadas.arqueirover.de"];

static SCHEMES: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)^(https?|geo|waze|maps|comgooglemaps|yandexmaps|tomtomgo|tomtomhome):"));
static COLLAPSED_SLASHES: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(https?):/*"));
static BARE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^[a-z0-9-]+(\.[a-z0-9-]+)+([/?#]|$)"));
static URL_IN_TEXT: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?i)(?:https?://|geo:|waze://|maps://|yandexmaps://|tomtomgo://)[^\s<>"']+"#));
static TRAILING_PUNCT: LazyLock<Regex> = LazyLock::new(|| re(r"[),.;!?]+$"));
static PAIR: LazyLock<Regex> =
    LazyLock::new(|| re(r"^\s*(-?[0-9]+(?:\.[0-9]+)?)\s*,\s*(-?[0-9]+(?:\.[0-9]+)?)"));
static LL_PREFIX: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^ll\."));
static PAREN_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re(r"\(.*\)$"));
static GOOGLE_PIN: LazyLock<Regex> = LazyLock::new(|| re(r"!3d(-?[0-9]+\.[0-9]+)!4d(-?[0-9]+\.[0-9]+)"));
static GOOGLE_AT: LazyLock<Regex> = LazyLock::new(|| re(r"@(-?[0-9]+\.[0-9]+),(-?[0-9]+\.[0-9]+)"));
static GOOGLE_PLACE: LazyLock<Regex> = LazyLock::new(|| re(r"/maps/(?:place|search)/([^/]+)"));
static WAZE_GEOHASH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)/ul/h([0-9a-z]{4,12})/?$"));
static OSM_HASH: LazyLock<Regex> =
    LazyLock::new(|| re(r"map=[0-9]+/(-?[0-9]+\.?[0-9]*)/(-?[0-9]+\.?[0-9]*)"));
static BING_SP: LazyLock<Regex> = LazyLock::new(|| re(r"point\.(-?[0-9]+\.?[0-9]*)_(-?[0-9]+\.?[0-9]*)"));
static TOMTOM_HOME: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)lat=(-?[0-9]+(?:\.[0-9]+)?).*?long=(-?[0-9]+(?:\.[0-9]+)?)"));
static GOOGLE_MAPS_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^maps\.google\.[a-z.]+$"));
static GOOGLE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^google\.[a-z.]+$"));
static GOOGLE_SHORT: LazyLock<Regex> = LazyLock::new(|| re(r"^(maps\.app\.)?goo\.gl$"));
static WAZE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+\.)?waze\.com$"));
static APPLE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^maps\.apple(\.com)?$"));
static OSM_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"(^|\.)openstreetmap\.org$"));
static HERE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^(share|wego)\.here\.com$"));
static YANDEX_MAPS_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^maps\.yandex\.[a-z.]+$"));
static YANDEX_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"^yandex\.[a-z.]+$"));

/// Converte texto em URL, aceitando entradas sem protocolo (ex.: "maps.google.com/...").
pub fn to_url(input: &str) -> Option<Url> {
    let s = input.trim();
    if s.is_empty() || s.len() > 4096 || s.chars().any(char::is_whitespace) {
        return None;
    }
    if SCHEMES.is_match(s) {
        // Corrige "https:/host" (barras duplas colapsadas por proxies).
        return Url::parse(&COLLAPSED_SLASHES.replace(s, "$1://")).ok();
    }
    if BARE_HOST.is_match(s) {
        return Url::parse(&format!("https://{s}")).ok();
    }
    None
}

/// Texto de compartilhamento ("Nome do lugar https://maps.app.goo.gl/…"):
/// devolve o primeiro link encontrado no texto.
pub fn extract_url_from_text(text: &str) -> Option<String> {
    let m = URL_IN_TEXT.find(text)?;
    Some(TRAILING_PUNCT.replace(m.as_str(), "").into_owned())
}

fn host(u: &Url) -> String {
    let h = u.host_str().unwrap_or("").to_ascii_lowercase();
    h.strip_prefix("www.").map(str::to_owned).unwrap_or(h)
}

pub fn is_site(u: &Url) -> bool {
    let h = u.host_str().unwrap_or("").to_ascii_lowercase();
    SITE_HOSTS.contains(&h.as_str())
}

/// Link curto do Google (`maps.app.goo.gl`, `goo.gl`): só abre resolvendo pela rede.
pub fn is_google_short(u: &Url) -> bool {
    GOOGLE_SHORT.is_match(&host(u))
}

pub fn is_google_maps(u: &Url) -> bool {
    let h = host(u);
    GOOGLE_MAPS_HOST.is_match(&h) || (GOOGLE_HOST.is_match(&h) && u.path().starts_with("/maps"))
}

pub fn is_waze(u: &Url) -> bool {
    u.scheme() == "waze" || WAZE_HOST.is_match(&host(u))
}

pub fn is_apple_maps(u: &Url) -> bool {
    u.scheme() == "maps" || APPLE_HOST.is_match(&host(u))
}

fn is_osm(u: &Url) -> bool {
    OSM_HOST.is_match(&host(u))
}

fn is_bing(u: &Url) -> bool {
    host(u) == "bing.com" && u.path().starts_with("/maps")
}

fn is_here(u: &Url) -> bool {
    HERE_HOST.is_match(&host(u))
}

fn is_yandex(u: &Url) -> bool {
    let h = host(u);
    u.scheme() == "yandexmaps"
        || YANDEX_MAPS_HOST.is_match(&h)
        || (YANDEX_HOST.is_match(&h) && u.path().starts_with("/maps"))
}

fn is_organic(u: &Url) -> bool {
    host(u) == "omaps.app"
}

fn is_tomtom(u: &Url) -> bool {
    matches!(u.scheme(), "tomtomgo" | "tomtomhome")
}

/// A URL é de um serviço de mapas (ou do conversor) que sabemos interpretar?
pub fn is_map_url(u: &Url) -> bool {
    matches!(u.scheme(), "geo" | "comgooglemaps")
        || is_site(u)
        || is_google_short(u)
        || is_google_maps(u)
        || is_waze(u)
        || is_apple_maps(u)
        || is_osm(u)
        || is_bing(u)
        || is_here(u)
        || is_yandex(u)
        || is_organic(u)
        || is_tomtom(u)
}

/// `decodeURIComponent` com `+` como espaço; se a decodificação falhar, o texto original.
fn decode_path(s: &str) -> String {
    let spaced = s.replace('+', " ");
    match percent_decode_str(&spaced).decode_utf8() {
        Ok(decoded) => decoded.into_owned(),
        Err(_) => s.to_owned(),
    }
}

/// Primeiro valor de um parâmetro da query, já decodificado.
fn param(u: &Url, name: &str) -> Option<String> {
    u.query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

/// Os dois primeiros números de "lat,lng[,resto]".
fn first_pair(s: &str) -> Option<LatLng> {
    let m = PAIR.captures(s)?;
    parse_coordinates(&format!("{},{}", &m[1], &m[2]))
}

/// Yandex escreve LONGITUDE,LATITUDE.
fn swapped(s: Option<String>) -> Option<LatLng> {
    let s = s?;
    let m = PAIR.captures(&s)?;
    parse_coordinates(&format!("{},{}", &m[2], &m[1]))
}

fn from_params(u: &Url, names: &[&str]) -> Option<LatLng> {
    names.iter().find_map(|name| {
        let v = param(u, name).filter(|v| !v.is_empty())?;
        // Waze usa "ll.38.5,-9.0" em ?to= / ?from=
        let v = LL_PREFIX.replace(&v, "");
        parse_coordinates(&PAREN_SUFFIX.replace(&v, ""))
    })
}

const BASE32: &str = "0123456789bcdefghjkmnpqrstuvwxyz";

/// Decodifica um geohash (usado nos links curtos do Waze: `waze.com/ul/h<geohash>`).
pub fn decode_geohash(hash: &str) -> Option<LatLng> {
    let mut even = true;
    let mut la = [-90.0f64, 90.0];
    let mut lo = [-180.0f64, 180.0];
    for ch in hash.to_ascii_lowercase().chars() {
        let idx = BASE32.find(ch)?;
        for bit in (0..5).rev() {
            let range = if even { &mut lo } else { &mut la };
            let mid = (range[0] + range[1]) / 2.0;
            if (idx >> bit) & 1 == 1 {
                range[0] = mid;
            } else {
                range[1] = mid;
            }
            even = !even;
        }
    }
    let c = LatLng::new((la[0] + la[1]) / 2.0, (lo[0] + lo[1]) / 2.0);
    c.is_valid().then_some(c)
}

fn google(u: &Url) -> Option<LatLng> {
    let href = decode_path(u.as_str());
    // !3d<lat>!4d<lng> é a posição exata do marcador (mais precisa que o @).
    if let Some(pin) = GOOGLE_PIN.captures_iter(&href).last() {
        if let Some(c) = parse_coordinates(&format!("{},{}", &pin[1], &pin[2])) {
            return Some(c);
        }
    }
    let names = [
        "q",
        "query",
        "ll",
        "sll",
        "destination",
        "daddr",
        "center",
        "viewpoint",
    ];
    if let Some(p) = from_params(u, &names) {
        return Some(p);
    }
    // /maps/place/<lat,lng>, /maps/search/<lat,lng>, /maps/dir/<a>/<b>
    for seg in u.path().split('/').rev().map(decode_path) {
        if seg.starts_with('@') {
            continue;
        }
        if let Some(c) = parse_coordinates(&seg) {
            return Some(c);
        }
    }
    let at = GOOGLE_AT.captures(u.path())?;
    parse_coordinates(&format!("{},{}", &at[1], &at[2]))
}

fn waze(u: &Url) -> Option<LatLng> {
    from_params(u, &["ll", "latlng", "to", "q", "from"])
        .or_else(|| decode_geohash(&WAZE_GEOHASH.captures(u.path())?[1]))
}

fn apple(u: &Url) -> Option<LatLng> {
    from_params(
        u,
        &["ll", "coordinate", "q", "daddr", "sll", "center", "destination"],
    )
}

fn osm(u: &Url) -> Option<LatLng> {
    if let (Some(lat), Some(lon)) = (param(u, "mlat"), param(u, "mlon")) {
        return parse_coordinates(&format!("{lat},{lon}"));
    }
    let m = OSM_HASH.captures(u.fragment()?)?;
    parse_coordinates(&format!("{},{}", &m[1], &m[2]))
}

fn bing(u: &Url) -> Option<LatLng> {
    if let Some(cp) = param(u, "cp") {
        return parse_coordinates(&cp.replacen('~', ",", 1));
    }
    let sp = param(u, "sp")?;
    let m = BING_SP.captures(&sp)?;
    parse_coordinates(&format!("{},{}", &m[1], &m[2]))
}

fn here(u: &Url) -> Option<LatLng> {
    // wego.here.com/?map=LAT,LNG,zoom,normal
    if let Some(map) = param(u, "map") {
        return first_pair(&map);
    }
    // share.here.com/l/LAT,LNG[,título] · /r/<A>/<B> (rota: primeiro ponto)
    u.path()
        .split('/')
        .skip(2)
        .map(decode_path)
        .find_map(|seg| first_pair(&seg))
}

fn yandex(u: &Url) -> Option<LatLng> {
    // ?rtext=LAT,LNG~LAT,LNG (rota, já em lat,lng): primeiro ponto
    if let Some(rtext) = param(u, "rtext") {
        if let Some(c) = first_pair(rtext.split('~').next().unwrap_or("")) {
            return Some(c);
        }
    }
    swapped(param(u, "pt"))
        .or_else(|| swapped(param(u, "whatshere[point]")))
        .or_else(|| swapped(param(u, "ll")))
}

/// `omaps.app/LAT,LNG[/nome]` (códigos curtos como `omaps.app/XXXX` não decodificam).
fn organic(u: &Url) -> Option<LatLng> {
    first_pair(&decode_path(u.path().split('/').nth(1).unwrap_or("")))
}

fn tomtom(u: &Url) -> Option<LatLng> {
    // tomtomgo://x-callback-url/navigate?destination=LAT,LNG
    if let Some(dest) = from_params(u, &["destination"]) {
        return Some(dest);
    }
    // tomtomhome:geo:action=show&lat=LAT&long=LNG
    let href = decode_path(u.as_str());
    let m = TOMTOM_HOME.captures(&href)?;
    parse_coordinates(&format!("{},{}", &m[1], &m[2]))
}

/// Link do conversor: `/?c=…`, `/LAT,LNG`, `/c/…`, `/coord/…`, `/https://maps…`.
/// Devolve o texto "de dentro", para ser interpretado de novo.
pub fn unwrap_site_url(u: &Url) -> Option<String> {
    if !is_site(u) {
        return None;
    }
    if u.path() == "/" || u.path().is_empty() {
        let c = param(u, "c").or_else(|| param(u, "coord"))?;
        let c = c.trim();
        return (!c.is_empty()).then(|| c.to_owned());
    }
    let raw = decode_path(&u.path()[1..].replace('+', "%2B"));
    let lower = raw.to_ascii_lowercase();
    let raw = if lower.starts_with("c/") {
        &raw[2..]
    } else if lower.starts_with("coord/") {
        &raw[6..]
    } else {
        &raw[..]
    };
    // A query string pertence à URL colada depois do domínio.
    let search = u.query().map(|q| format!("?{q}")).unwrap_or_default();
    let joined = if parse_coordinates(raw).is_some() {
        raw.to_owned()
    } else {
        format!("{raw}{search}")
    };
    let joined = joined.trim();
    (!joined.is_empty()).then(|| joined.to_owned())
}

/// Extrai coordenadas de uma URL de mapa, sem acessar a rede.
pub fn extract_from_url(u: &Url, depth: u8) -> Option<LatLng> {
    if is_site(u) {
        let inner = unwrap_site_url(u)?;
        return if depth < 3 {
            parse_input_at(&inner, depth + 1)
        } else {
            None
        };
    }
    match u.scheme() {
        "geo" => {
            // geo:38.5,-9.0 · geo:0,0?q=38.5,-9.0(Nome) · geo:0,0?q=Nome (busca por nome)
            if let Some(q) = from_params(u, &["q"]) {
                return Some(q);
            }
            let c = first_pair(u.path().split(';').next().unwrap_or(""))?;
            // 0,0 significa "sem posição": quem tiver ?q= com nome vai para a busca.
            return (!(c.lat == 0.0 && c.lng == 0.0)).then_some(c);
        }
        "comgooglemaps" => return from_params(u, &["q", "center", "daddr"]),
        _ => {}
    }
    if is_google_maps(u) {
        google(u)
    } else if is_waze(u) {
        waze(u)
    } else if is_apple_maps(u) {
        apple(u)
    } else if is_osm(u) {
        osm(u)
    } else if is_bing(u) {
        bing(u)
    } else if is_here(u) {
        here(u)
    } else if is_yandex(u) {
        yandex(u)
    } else if is_organic(u) {
        organic(u)
    } else if is_tomtom(u) {
        tomtom(u)
    } else {
        None
    }
}

/// Nome ou endereço do lugar na URL, para a busca quando não há coordenadas.
pub fn place_query(u: &Url) -> Option<String> {
    let from_param = ["q", "query", "destination", "daddr", "address", "name"]
        .iter()
        .find_map(|n| {
            let v = PAREN_SUFFIX.replace(&param(u, n)?, "").into_owned();
            (v.trim().chars().count() > 1 && parse_coordinates(&v).is_none()).then_some(v)
        });
    if let Some(v) = from_param {
        return Some(v.trim().to_owned());
    }
    if is_google_maps(u) {
        let m = GOOGLE_PLACE.captures(u.path())?;
        let name = decode_path(&m[1]);
        let name = name.trim();
        return (!name.is_empty()).then(|| name.to_owned());
    }
    None
}

/// Interpreta qualquer entrada sem rede: coordenadas, URL de mapa, link do
/// conversor ou texto de compartilhamento com um link dentro.
pub fn parse_input(input: &str) -> Option<LatLng> {
    parse_input_at(input, 0)
}

fn parse_input_at(input: &str, depth: u8) -> Option<LatLng> {
    if let Some(direct) = parse_coordinates(input) {
        return Some(direct);
    }
    if let Some(u) = to_url(input) {
        return if is_map_url(&u) {
            extract_from_url(&u, depth)
        } else {
            None
        };
    }
    let in_text = extract_url_from_text(input)?;
    if in_text != input.trim() {
        parse_input_at(&in_text, depth)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(input: &str) -> Option<LatLng> {
        let u = to_url(input).unwrap_or_else(|| panic!("não virou URL: {input}"));
        extract_from_url(&u, 0)
    }

    fn close(input: &str, lat: f64, lng: f64) {
        let c = from(input).unwrap_or_else(|| panic!("sem coordenadas: {input}"));
        assert!((c.lat - lat).abs() < 5e-5, "{input}: lat {}", c.lat);
        assert!((c.lng - lng).abs() < 5e-5, "{input}: lng {}", c.lng);
    }

    #[test]
    fn google_q_codificado() {
        close(
            "https://maps.google.com/maps?q=38.5349409%2C-9.006521&z=17&hl=en",
            38.5349409,
            -9.006521,
        );
    }

    #[test]
    fn google_barra_dupla_colapsada() {
        close(
            "https:/maps.google.com/maps?q=38.5349409%2C-9.006521",
            38.5349409,
            -9.006521,
        );
    }

    #[test]
    fn google_search_de_link_curto_expandido() {
        close(
            "https://www.google.com/maps/search/38.653984,+-9.066794?entry=tts",
            38.653984,
            -9.066794,
        );
    }

    #[test]
    fn google_prioriza_o_marcador() {
        close(
            "https://www.google.com/maps/place/Torre+de+Bel%C3%A9m/@38.6916,-9.2200,17z/data=!3m1!4b1!4m6!3m5!8m2!3d38.6915837!4d-9.2159718",
            38.6915837,
            -9.2159718,
        );
    }

    #[test]
    fn google_at_api_regionais_e_sem_protocolo() {
        close(
            "https://www.google.com/maps/@38.7223,-9.1393,15z",
            38.7223,
            -9.1393,
        );
        close(
            "https://www.google.com/maps/search/?api=1&query=38.7,-9.1",
            38.7,
            -9.1,
        );
        close("https://www.google.com.br/maps?q=-23.55,-46.63", -23.55, -46.63);
        close("maps.google.com/?q=38.7,-9.1", 38.7, -9.1);
        close("https://www.google.com/maps/dir/38.7,-9.1/38.8,-9.2", 38.8, -9.2);
    }

    #[test]
    fn google_lugar_por_nome() {
        let u = to_url("https://www.google.com/maps/place/Torre+de+Bel%C3%A9m,+Lisboa").unwrap();
        assert_eq!(extract_from_url(&u, 0), None);
        assert_eq!(place_query(&u).as_deref(), Some("Torre de Belém, Lisboa"));
    }

    #[test]
    fn google_link_curto_reconhecido() {
        let u = to_url("https://maps.app.goo.gl/B6kwLzPfcJHKHPeh6").unwrap();
        assert!(is_map_url(&u));
        assert!(is_google_short(&u));
        assert_eq!(extract_from_url(&u, 0), None);
    }

    #[test]
    fn waze() {
        close(
            "https://waze.com/ul?ll=38.5349,-9.0065&navigate=yes",
            38.5349,
            -9.0065,
        );
        close(
            "https://www.waze.com/pt-BR/live-map/directions?to=ll.38.5349%2C-9.0065",
            38.5349,
            -9.0065,
        );
        close(
            "https://www.waze.com/live-map/directions?latlng=38.5349%2C-9.0065",
            38.5349,
            -9.0065,
        );
        close("waze://?ll=38.5349,-9.0065&navigate=yes", 38.5349, -9.0065);
    }

    #[test]
    fn waze_geohash() {
        let c = from("https://waze.com/ul/heycs20b2qe").unwrap();
        assert!((c.lat - 38.72).abs() < 0.05);
        assert!((c.lng + 9.14).abs() < 0.05);
    }

    #[test]
    fn apple_maps() {
        close(
            "https://maps.apple.com/?ll=38.5349,-9.0065&q=Pin",
            38.5349,
            -9.0065,
        );
        close(
            "https://maps.apple.com/place?coordinate=38.5349,-9.0065&name=Teste",
            38.5349,
            -9.0065,
        );
        close("https://maps.apple.com/?q=38.5349,-9.0065", 38.5349, -9.0065);
        close("https://maps.apple.com/?daddr=38.5349,-9.0065", 38.5349, -9.0065);
        close("maps://?ll=38.5349,-9.0065", 38.5349, -9.0065);
    }

    #[test]
    fn geo_osm_e_bing() {
        close("geo:38.5349,-9.0065", 38.5349, -9.0065);
        close("geo:0,0?q=38.5349,-9.0065(Casa)", 38.5349, -9.0065);
        close(
            "https://www.openstreetmap.org/#map=17/38.5349/-9.0065",
            38.5349,
            -9.0065,
        );
        close("https://www.bing.com/maps?cp=38.5349~-9.0065", 38.5349, -9.0065);
    }

    #[test]
    fn here_yandex_organic_tomtom() {
        close("https://share.here.com/l/38.5349,-9.0065,Casa", 38.5349, -9.0065);
        close(
            "https://wego.here.com/?map=38.5349,-9.0065,15,normal",
            38.5349,
            -9.0065,
        );
        close(
            "https://yandex.com/maps/?pt=-9.0065,38.5349&z=15",
            38.5349,
            -9.0065,
        );
        close(
            "https://yandex.ru/maps/?rtext=38.5349,-9.0065~38.6,-9.1",
            38.5349,
            -9.0065,
        );
        close("https://omaps.app/38.5349,-9.0065/Casa", 38.5349, -9.0065);
        close(
            "tomtomgo://x-callback-url/navigate?destination=38.5349,-9.0065",
            38.5349,
            -9.0065,
        );
    }

    #[test]
    fn link_do_conversor() {
        close(
            "https://coordenadas.arqueirover.de/?c=38.5349,-9.0065",
            38.5349,
            -9.0065,
        );
        close(
            "https://coordenadas.arqueirover.de/38.5349,-9.0065",
            38.5349,
            -9.0065,
        );
    }

    #[test]
    fn parse_input_aceita_coordenadas_urls_e_texto() {
        assert_eq!(parse_input("38.5, -9.0"), Some(LatLng::new(38.5, -9.0)));
        assert_eq!(
            parse_input("https://waze.com/ul?ll=38.5,-9.0"),
            Some(LatLng::new(38.5, -9.0))
        );
        assert_eq!(
            parse_input("Olha aqui: https://waze.com/ul?ll=38.5,-9.0."),
            Some(LatLng::new(38.5, -9.0))
        );
        assert_eq!(parse_input("https://exemplo.com/?q=38.5,-9.0"), None);
        assert_eq!(parse_input("qualquer coisa"), None);
    }

    #[test]
    fn geohash_conhecido() {
        let c = decode_geohash("eycs210vwzg").unwrap();
        assert!((c.lat - 38.7223).abs() < 5e-4);
        assert!((c.lng + 9.1393).abs() < 5e-4);
    }
}
