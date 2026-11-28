//! Resolve links que não trazem coordenadas na própria URL (links curtos
//! `maps.app.goo.gl`, `waze.com/ul/h…`, `maps.apple/p/…`, lugares por nome).
//! Port de `src/lib/server/resolve.ts` do site.
//!
//! Segurança (anti-SSRF): só acessa hosts de mapas conhecidos por HTTPS, valida
//! CADA redirecionamento, usa tempo limite curto e limita o tamanho da resposta.

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use async_trait::async_trait;
use regex::Regex;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::cache::{Cache, CacheExt};
use crate::coords::{parse_coordinates, re, LatLng};
use crate::geocode::Geocoder;
use crate::map_urls::{
    extract_from_url, extract_url_from_text, is_apple_maps, is_google_maps, is_google_short, is_map_url,
    is_site, is_waze, parse_input, place_query, to_url, unwrap_site_url,
};

const UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
const MAX_REDIRECTS: usize = 5;
const MAX_BYTES: usize = 1_500_000;
const TIMEOUT: Duration = Duration::from_secs(6);
const LINK_TTL: Duration = Duration::from_secs(30 * 24 * 3600);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedPlace {
    pub lat: f64,
    pub lng: f64,
    /// Nome do lugar, quando o link trouxer um.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Lista fixa: só estes serviços podem ser acessados pelo app.
pub fn can_fetch(u: &Url) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none_or(|p| p == 443)
        && (is_google_short(u) || is_google_maps(u) || is_waze(u) || is_apple_maps(u))
}

static GOOGLE_HOST: LazyLock<Regex> = LazyLock::new(|| re(r"(^|\.)google\.[a-z.]+$"));

fn is_google_host(u: &Url) -> bool {
    is_google_short(u) || GOOGLE_HOST.is_match(u.host_str().unwrap_or(""))
}

/// Coordenadas confiáveis dentro do HTML. Não usa o `center=`, o `[[[alt,lng,lat]`
/// nem o `/@lat,lng` do Google: em páginas de lugar por nome, eles trazem a
/// posição estimada pelo IP de quem pediu, e não a do lugar.
pub fn from_html(html: &str) -> Option<LatLng> {
    if html.is_empty() {
        return None;
    }
    let meta = |prop: &str| -> Option<String> {
        let pattern = format!(
            r#"(?i)<meta[^>]+(?:property|name)=["']{}["'][^>]+content=["']([^"']+)"#,
            regex::escape(prop)
        );
        Some(re(&pattern).captures(html)?[1].to_owned())
    };
    // Apple Maps: <meta property="place:location:latitude" ...>
    let lat = meta("place:location:latitude").or_else(|| meta("og:latitude"));
    let lng = meta("place:location:longitude").or_else(|| meta("og:longitude"));
    if let (Some(lat), Some(lng)) = (lat, lng) {
        if let Some(c) = parse_coordinates(&format!("{lat},{lng}")) {
            return Some(c);
        }
    }
    if let Some(geo) = meta("geo.position").or_else(|| meta("ICBM")) {
        if let Some(c) = parse_coordinates(&geo.replacen(';', ",", 1)) {
            return Some(c);
        }
    }
    // Google: marcador do lugar (o "@lat,lng" do HTML pode ser só o centro da tela).
    static PIN: LazyLock<Regex> = LazyLock::new(|| re(r"!3d(-?[0-9]+\.[0-9]+)!4d(-?[0-9]+\.[0-9]+)"));
    let pin = PIN.captures(html)?;
    parse_coordinates(&format!("{},{}", &pin[1], &pin[2]))
}

/// Resposta de uma página, já limitada em tamanho.
#[derive(Debug, Clone, Default)]
pub struct Page {
    pub status: u16,
    pub location: Option<String>,
    pub is_html: bool,
    pub body: String,
}

#[async_trait]
pub trait PageFetcher: Send + Sync {
    /// Pede a página SEM seguir redirecionamentos (quem decide é o resolvedor).
    async fn get(&self, url: &Url, google_cookie: bool) -> Result<Page, String>;
}

pub struct HttpFetcher {
    client: reqwest::Client,
}

impl HttpFetcher {
    pub fn new() -> Result<Self, reqwest::Error> {
        let client = crate::with_tls_roots(reqwest::Client::builder())
            .redirect(reqwest::redirect::Policy::none())
            .timeout(TIMEOUT)
            .build()?;
        Ok(Self { client })
    }
}

#[async_trait]
impl PageFetcher for HttpFetcher {
    async fn get(&self, url: &Url, google_cookie: bool) -> Result<Page, String> {
        let mut request = self
            .client
            .get(url.as_str())
            .header("User-Agent", UA)
            .header("Accept-Language", "pt-BR,pt;q=0.9,en;q=0.8");
        // Evita a página de consentimento de cookies do Google na Europa.
        if google_cookie {
            request = request.header("Cookie", "SOCS=CAI; CONSENT=YES+");
        }
        let mut response = request.send().await.map_err(|e| e.without_url().to_string())?;
        let status = response.status();
        let location = response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        if status.is_redirection() && location.is_some() {
            return Ok(Page {
                status: status.as_u16(),
                location,
                ..Page::default()
            });
        }
        let is_html = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|t| t.contains("html"));
        let mut bytes = Vec::new();
        if status.is_success() && is_html {
            while bytes.len() < MAX_BYTES {
                match response.chunk().await.map_err(|e| e.without_url().to_string())? {
                    Some(chunk) => bytes.extend_from_slice(&chunk),
                    None => break,
                }
            }
        }
        Ok(Page {
            status: status.as_u16(),
            location: None,
            is_html,
            body: String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_BYTES)]).into_owned(),
        })
    }
}

pub struct Resolver {
    geocoder: Arc<Geocoder>,
    cache: Arc<dyn Cache>,
    fetcher: Arc<dyn PageFetcher>,
}

impl Resolver {
    pub fn new(geocoder: Arc<Geocoder>, cache: Arc<dyn Cache>, fetcher: Arc<dyn PageFetcher>) -> Self {
        Self {
            geocoder,
            cache,
            fetcher,
        }
    }

    /// Segue os redirecionamentos, validando cada um contra a lista fixa.
    async fn follow(&self, start: Url) -> Result<(Url, String), String> {
        let mut url = start;
        for i in 0..=MAX_REDIRECTS {
            if !can_fetch(&url) {
                break;
            }
            // Se a URL atual já tem coordenadas, não precisa continuar.
            if i > 0 && extract_from_url(&url, 0).is_some() {
                return Ok((url, String::new()));
            }
            let page = self.fetcher.get(&url, is_google_host(&url)).await?;
            if (300..400).contains(&page.status) {
                if let Some(location) = page.location {
                    url = url.join(&location).map_err(|e| e.to_string())?;
                    continue;
                }
            }
            let html = if (200..300).contains(&page.status) && page.is_html {
                page.body
            } else {
                String::new()
            };
            return Ok((url, html));
        }
        Ok((url, String::new()))
    }

    /// Resolve coordenadas de qualquer entrada, acessando a rede só quando necessário.
    pub async fn resolve_input(&self, input: &str) -> Option<ResolvedPlace> {
        let mut input = input.to_owned();
        let mut depth = 0;
        let start = loop {
            if let Some(local) = parse_input(&input) {
                return Some(ResolvedPlace {
                    lat: local.lat,
                    lng: local.lng,
                    label: None,
                });
            }
            if depth > 2 {
                return None;
            }
            match to_url(&input) {
                // Texto de compartilhamento: "Nome do lugar https://maps.app.goo.gl/…"
                None => {
                    let inner = extract_url_from_text(&input).filter(|t| *t != input.trim())?;
                    input = inner;
                    depth += 1;
                }
                Some(url) if !is_map_url(&url) => return None,
                // Link do conversor com um link de mapa dentro: resolve o de dentro.
                Some(url) if is_site(&url) => {
                    input = unwrap_site_url(&url)?;
                    depth += 1;
                }
                Some(url) => break url,
            }
        };

        let key = format!("link:v1:{}", start.as_str());
        if let Some(cached) = self.cache.get::<ResolvedPlace>(&key) {
            return Some(cached);
        }

        // Falha de rede vira "não achei": o app segue para a busca.
        let (url, html) = self.follow(start.clone()).await.ok()?;
        let name = place_query(&url).or_else(|| place_query(&start));
        let label = name
            .as_deref()
            .and_then(|n| n.split(',').next())
            .map(str::trim)
            .filter(|l| !l.is_empty());
        let label = label.map(str::to_owned);

        let found = extract_from_url(&url, 0).or_else(|| from_html(&html));
        let mut result = found.map(|c| ResolvedPlace {
            lat: c.lat,
            lng: c.lng,
            label: label.clone(),
        });
        if result.is_none() {
            if let Some(name) = &name {
                result = self.geocoder.search(name, None).await.map(|g| ResolvedPlace {
                    lat: g.lat,
                    lng: g.lng,
                    label: Some(g.label),
                });
            }
        }
        // Só guarda acertos: falhas (rede, tempo esgotado) podem ser temporárias.
        if let Some(r) = &result {
            self.cache.set(&key, r, LINK_TTL);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::MemoryCache;
    use crate::geocode::{BBox, GeocodeProvider, GeocodeResult};
    use crate::resilience::Attempt;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn u(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn lista_fixa_so_https_de_servicos_de_mapas() {
        let ok = |s: &str| can_fetch(&u(s));
        assert!(ok("https://maps.app.goo.gl/abc"));
        assert!(ok("https://www.google.com/maps/place/X"));
        assert!(ok("https://waze.com/ul/hxyz"));
        assert!(ok("https://maps.apple/p/abc"));
        assert!(ok("https://maps.app.goo.gl:443/abc"));
        for bad in [
            "http://maps.app.goo.gl/abc",
            "https://example.com/maps",
            "https://169.254.169.254/latest/meta-data",
            "https://localhost/maps",
            "https://maps.app.goo.gl.evil.com/abc",
            "https://user:pass@maps.app.goo.gl/abc",
            "https://maps.app.goo.gl:8443/abc",
            "https://evil.com/?u=https://maps.app.goo.gl/abc",
        ] {
            assert!(!ok(bad), "{bad}");
        }
    }

    #[test]
    fn coordenadas_do_html() {
        let apple = r#"<meta property="place:location:latitude" content="38.7"><meta property="place:location:longitude" content="-9.1">"#;
        assert_eq!(from_html(apple), Some(LatLng::new(38.7, -9.1)));
        assert_eq!(
            from_html("...!3d38.7098!4d-9.1326..."),
            Some(LatLng::new(38.7098, -9.1326))
        );
        assert_eq!(
            from_html(r#"<meta name="ICBM" content="38.7; -9.1">"#),
            Some(LatLng::new(38.7, -9.1))
        );
        // O "@lat,lng" do Google não vale: pode ser a posição de quem pediu.
        assert_eq!(from_html("/maps/@38.7,-9.1,15z"), None);
        assert_eq!(from_html("<html>nada</html>"), None);
        assert_eq!(from_html(""), None);
    }

    // ---- resolvedor com rede falsa ----

    #[derive(Default)]
    struct Fake {
        pages: HashMap<String, Page>,
        hops: Mutex<Vec<String>>,
    }

    #[async_trait]
    impl PageFetcher for Fake {
        async fn get(&self, url: &Url, _: bool) -> Result<Page, String> {
            self.hops.lock().unwrap().push(url.to_string());
            self.pages
                .get(url.as_str())
                .cloned()
                .ok_or_else(|| "sem resposta".to_owned())
        }
    }

    fn redirect(to: &str) -> Page {
        Page {
            status: 302,
            location: Some(to.into()),
            ..Page::default()
        }
    }

    fn html(body: &str) -> Page {
        Page {
            status: 200,
            is_html: true,
            body: body.into(),
            ..Page::default()
        }
    }

    struct Geo;

    #[async_trait]
    impl GeocodeProvider for Geo {
        fn name(&self) -> &str {
            "geo"
        }
        async fn search(&self, q: &str, _: Option<BBox>) -> Result<Option<GeocodeResult>, Attempt<()>> {
            Ok(Some(GeocodeResult {
                lat: 38.7,
                lng: -9.1,
                label: q.into(),
                confidence: 1.0,
                provider: "geo".into(),
            }))
        }
        async fn reverse(&self, _: LatLng) -> Result<Option<String>, Attempt<()>> {
            Ok(None)
        }
        async fn area(&self, _: LatLng) -> Result<Option<String>, Attempt<()>> {
            Ok(None)
        }
    }

    fn resolver(fake: Fake, geo: bool) -> (Resolver, Arc<Fake>) {
        let cache: Arc<dyn Cache> = Arc::new(MemoryCache::new(100));
        let providers: Vec<Arc<dyn GeocodeProvider>> = if geo { vec![Arc::new(Geo)] } else { vec![] };
        let geocoder = Arc::new(Geocoder::new(providers, cache.clone()));
        let fake = Arc::new(fake);
        (Resolver::new(geocoder, cache, fake.clone()), fake)
    }

    #[tokio::test]
    async fn segue_o_link_curto_ate_a_url_com_coordenadas() {
        let mut fake = Fake::default();
        fake.pages.insert(
            "https://maps.app.goo.gl/abc".into(),
            redirect("https://www.google.com/maps/place/Casa/@38.7,-9.1,17z/data=!3d38.7098!4d-9.1326"),
        );
        let (r, fake) = resolver(fake, false);
        let found = r.resolve_input("https://maps.app.goo.gl/abc").await.unwrap();
        assert_eq!((found.lat, found.lng), (38.7098, -9.1326));
        assert_eq!(found.label.as_deref(), Some("Casa"));
        // Já tinha coordenadas na segunda URL: não foi buscar a página.
        assert_eq!(fake.hops.lock().unwrap().len(), 1);
        // Segunda vez vem do cache.
        r.resolve_input("https://maps.app.goo.gl/abc").await.unwrap();
        assert_eq!(fake.hops.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn nao_segue_redirecionamento_para_fora_da_lista() {
        let mut fake = Fake::default();
        fake.pages.insert(
            "https://maps.app.goo.gl/abc".into(),
            redirect("https://evil.com/steal"),
        );
        let (r, fake) = resolver(fake, false);
        assert_eq!(r.resolve_input("https://maps.app.goo.gl/abc").await, None);
        assert_eq!(fake.hops.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn le_o_html_e_cai_na_busca_por_nome() {
        let mut fake = Fake::default();
        fake.pages.insert("https://maps.apple/p/xyz".into(), html(r#"<meta property="place:location:latitude" content="38.7"><meta property="place:location:longitude" content="-9.1">"#));
        fake.pages.insert(
            "https://www.google.com/maps/place/Torre+de+Bel%C3%A9m".into(),
            html("sem coordenadas"),
        );
        let (r, _) = resolver(fake, true);
        let apple = r.resolve_input("https://maps.apple/p/xyz").await.unwrap();
        assert_eq!((apple.lat, apple.lng), (38.7, -9.1));
        let by_name = r
            .resolve_input("https://www.google.com/maps/place/Torre+de+Belém")
            .await
            .unwrap();
        assert_eq!((by_name.lat, by_name.lng), (38.7, -9.1));
        assert_eq!(by_name.label.as_deref(), Some("Torre de Belém"));
    }

    #[tokio::test]
    async fn entradas_locais_nao_usam_a_rede() {
        let (r, fake) = resolver(Fake::default(), false);
        assert_eq!(
            r.resolve_input("38.5, -9.0").await.map(|p| (p.lat, p.lng)),
            Some((38.5, -9.0))
        );
        assert_eq!(
            r.resolve_input("Veja https://waze.com/ul?ll=38.5,-9.0")
                .await
                .map(|p| p.lat),
            Some(38.5)
        );
        assert_eq!(r.resolve_input("https://exemplo.com/x").await, None);
        assert_eq!(r.resolve_input("texto qualquer").await, None);
        assert!(fake.hops.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn falha_de_rede_nao_vira_erro_nem_cache() {
        let (r, fake) = resolver(Fake::default(), false);
        assert_eq!(r.resolve_input("https://maps.app.goo.gl/zzz").await, None);
        assert_eq!(r.resolve_input("https://maps.app.goo.gl/zzz").await, None);
        assert_eq!(fake.hops.lock().unwrap().len(), 2); // tentou de novo
    }
}
