//! Link compartilhável da rota.
//!
//! Port de `src/lib/share-link.ts` do site (0.8.2). Só leva coordenadas,
//! tempos, travas, pausas e a hora: nenhum nome ou texto livre viaja no link
//! (os nomes são buscados de novo por quem abre), o que fecha a porta para
//! injeção de HTML ou de texto.
//!
//! Dois formatos, ambos aceitos na leitura:
//!
//! ```text
//! Caminho:    /r/<início>/<fim>/<parada1>/<parada2>/…[/<hora>]
//! Parâmetros: /?s=<início>&e=<fim>&p1=<parada1>&p2=<parada2>…[&t=<hora>]
//! ```
//!
//! - Local: `lat,lng` com ponto decimal. Permanência opcional em minutos
//!   depois de `@`: `38.7,-9.1@15`.
//! - Parada travada: `l` no fim (`38.7,-9.1@15l`). O `!` antigo ainda é lido.
//! - Hora de chegada nesta parada ("chegar até"): `c` no fim (`38.7,-9.1@15lc`).
//!   O `^` antigo ainda é lido.
//! - Fim: `s` volta ao início; `-` termina na última parada. Nos parâmetros,
//!   sem `e` também quer dizer sem fim.
//! - Pausa para descanso: `b<minutos>` no lugar de uma parada (`b20`).
//! - Hora: `d` (saída) ou `a` (chegada) + `AAAAMMDDhhmm`, hora local
//!   (`d202611190830`). No caminho é o último segmento; nos parâmetros, `t=`.
//!
//! Extensão dos apps (o site ignora): o apelido que a pessoa deu a uma parada vai em
//! parâmetros `n<k>=<apelido>` (texto percent-encoded), onde `k` é a posição do item no
//! link, a mesma de `p<k>` (começa em 1 e conta as pausas): `/r/…?n2=Padaria%20do%20Z%C3%A9`.
//! É só texto limpo (sem controles nem `<` e `>`, até 120 caracteres) e a tela o mostra
//! sempre como texto, nunca como HTML.

use std::sync::LazyLock;

use percent_encoding::percent_decode_str;
use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::coords::re;
use crate::{MAX_DWELL_MINUTES, MAX_STOPS};

/// Limite de itens (paradas + pausas) num link.
const MAX_ITEMS: usize = MAX_STOPS * 2 + 1;

/// Domínio oficial aceito nos links HTTP/HTTPS do planejador.
pub const SHARE_HOST: &str = "rotas.arqueirover.de";

fn is_allowed_web_host(host: &str) -> bool {
    let h = host.trim_end_matches('.').to_ascii_lowercase();
    h == SHARE_HOST || h == format!("www.{SHARE_HOST}")
}

/// Extrai `(pathname, search)` de uma URL reconhecida pelo app:
/// - `https://rotas.arqueirover.de/…` ou `http://rotas.arqueirover.de/…` (com ou sem `www.` ou esquema)
/// - `rotas://…`
/// - `routes://…`
pub fn shared_parts_of_url(raw: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(char::is_control) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let candidate = if lower == SHARE_HOST
        || lower == format!("www.{SHARE_HOST}")
        || lower.starts_with(&format!("{SHARE_HOST}/"))
        || lower.starts_with(&format!("{SHARE_HOST}?"))
        || lower.starts_with(&format!("www.{SHARE_HOST}/"))
        || lower.starts_with(&format!("www.{SHARE_HOST}?"))
    {
        format!("https://{trimmed}")
    } else {
        trimmed.to_owned()
    };

    let u = url::Url::parse(&candidate).ok()?;
    let search = u.query().map(|q| format!("?{q}")).unwrap_or_default();
    match u.scheme() {
        "https" | "http" => {
            if !u.host_str().is_some_and(is_allowed_web_host) {
                return None;
            }
            let path = if u.path().is_empty() { "/" } else { u.path() };
            Some((path.to_owned(), search))
        }
        "rotas" | "routes" => {
            let raw_path = match u.host_str() {
                None | Some("") => u.path().to_owned(),
                Some(h) if is_allowed_web_host(h) => u.path().to_owned(),
                Some(h) => format!("/{h}{}", u.path()),
            };
            let trimmed_end = raw_path.trim_end_matches('/');
            let pathname = if trimmed_end.is_empty() {
                "/".to_owned()
            } else if trimmed_end.starts_with('/') {
                trimmed_end.to_owned()
            } else {
                format!("/{trimmed_end}")
            };
            Some((pathname, search))
        }
        _ => None,
    }
}

/// Confere se o texto é um endereço do app (`rotas.arqueirover.de`, `rotas://` ou `routes://`).
pub fn is_shared_app_url(raw: &str) -> bool {
    shared_parts_of_url(raw).is_some()
}

/// Lê uma rota compartilhada diretamente de uma URL completa (`rotas.arqueirover.de`, `rotas://` ou `routes://`).
pub fn parse_shared_url(raw: &str) -> Option<SharedRoute> {
    let (pathname, search) = shared_parts_of_url(raw)?;
    parse_shared_route(&pathname, &search)
}

static POINT: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(-?[0-9]{1,2}(?:\.[0-9]{1,7})?),(-?[0-9]{1,3}(?:\.[0-9]{1,7})?)(?:@([0-9]{1,3}))?([l!])?([c^])?$")
});
static BREAK: LazyLock<Regex> = LazyLock::new(|| re(r"^b([0-9]{1,3})$"));
static TIME: LazyLock<Regex> =
    LazyLock::new(|| re(r"^([da])([0-9]{4})([0-9]{2})([0-9]{2})([0-9]{2})([0-9]{2})$"));
static NUMBERED: LazyLock<Regex> = LazyLock::new(|| re(r"^[ps]([0-9]{1,2})$"));
static NICKNAME_KEY: LazyLock<Regex> = LazyLock::new(|| re(r"^n([0-9]{1,2})$"));

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedPoint {
    pub lat: f64,
    pub lng: f64,
    pub dwell_minutes: u32,
    /// Parada travada na posição em que aparece no link.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// A hora "chegar até" do link vale na chegada a esta parada.
    #[serde(default, skip_serializing_if = "is_false")]
    pub arrive_here: bool,
    /// Apelido dado pela pessoa à parada (só texto limpo; vai em `n<k>=` no link).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
}

/// Tamanho máximo de um apelido (o mesmo limite do campo de renomear).
pub const MAX_NICKNAME_CHARS: usize = 120;

/// Apelido limpo: sem controles nem `<` e `>`, espaços normalizados e no máximo 120 caracteres.
/// Vazio depois de limpar vira `None`.
pub fn clean_nickname(raw: &str) -> Option<String> {
    let kept: String = raw.chars().filter(|c| !c.is_control() && *c != '<' && *c != '>').collect();
    let text: String = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().take(MAX_NICKNAME_CHARS).collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

impl SharedPoint {
    pub fn new(lat: f64, lng: f64, dwell_minutes: u32) -> Self {
        Self {
            lat,
            lng,
            dwell_minutes,
            locked: false,
            arrive_here: false,
            nickname: None,
        }
    }

    /// Início e fim são fixos: a trava e a hora na parada não se aplicam a eles.
    fn unlocked(&self) -> Self {
        Self::new(self.lat, self.lng, self.dwell_minutes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeMode {
    Depart,
    Arrive,
}

/// Hora escolhida, de saída ou de chegada, no formato `AAAA-MM-DDThh:mm` (hora local).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedTime {
    pub mode: TimeMode,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum SharedItem {
    Stop(SharedPoint),
    Break { minutes: u32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SharedEnd {
    /// Termina na última parada.
    None,
    /// Volta ao início.
    Start,
    Point(SharedPoint),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SharedRoute {
    pub start: SharedPoint,
    pub end: SharedEnd,
    pub items: Vec<SharedItem>,
    pub time: Option<SharedTime>,
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => 29,
        2 => 28,
        _ => 0,
    }
}

/// `Ok(None)` = sem hora no link; `Err(())` = hora inválida (o link inteiro é recusado).
///
/// Diferença do site: o JavaScript também recusava uma hora que não existe no
/// fuso do aparelho (o pulo do horário de verão). Aqui a hora local é aceita
/// e quem resolve o fuso é o planejamento.
#[allow(clippy::result_unit_err)]
fn parse_time(token: Option<&str>) -> Result<Option<SharedTime>, ()> {
    let Some(token) = token.filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let m = TIME.captures(token).ok_or(())?;
    let n = |i: usize| m[i].parse::<u32>().unwrap_or(u32::MAX);
    let (year, month, day, hour, minute) = (n(2), n(3), n(4), n(5), n(6));
    // Data impossível (31/02, 25h…) não passa.
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) || hour > 23 || minute > 59
    {
        return Err(());
    }
    let mode = if &m[1] == "d" {
        TimeMode::Depart
    } else {
        TimeMode::Arrive
    };
    Ok(Some(SharedTime {
        mode,
        at: format!("{}-{}-{}T{}:{}", &m[2], &m[3], &m[4], &m[5], &m[6]),
    }))
}

fn parse_point(token: &str) -> Option<SharedPoint> {
    let m = POINT.captures(token)?;
    let lat: f64 = m[1].parse().ok()?;
    let lng: f64 = m[2].parse().ok()?;
    let dwell: u32 = m.get(3).map_or(Some(0), |d| d.as_str().parse().ok())?;
    if lat.abs() > 90.0 || lng.abs() > 180.0 || dwell > MAX_DWELL_MINUTES {
        return None;
    }
    Some(SharedPoint {
        lat,
        lng,
        dwell_minutes: dwell,
        locked: m.get(4).is_some(),
        arrive_here: m.get(5).is_some(),
        nickname: None,
    })
}

fn parse_item(token: &str) -> Option<SharedItem> {
    if let Some(b) = BREAK.captures(token) {
        let minutes: u32 = b[1].parse().ok()?;
        return (1..=MAX_DWELL_MINUTES)
            .contains(&minutes)
            .then_some(SharedItem::Break { minutes });
    }
    parse_point(token).map(SharedItem::Stop)
}

fn parse_end(token: Option<&str>) -> Option<SharedEnd> {
    match token {
        None | Some("") | Some("-") => Some(SharedEnd::None),
        Some("s") => Some(SharedEnd::Start),
        Some(t) => parse_point(t).map(|p| SharedEnd::Point(p.unlocked())),
    }
}

fn build(
    start: &str,
    end: Option<&str>,
    mut items: Vec<String>,
    mut time: Option<String>,
    nicknames: &[(usize, String)],
) -> Option<SharedRoute> {
    // No formato de caminho, a hora vem como último segmento.
    if time.is_none() && items.last().is_some_and(|last| TIME.is_match(last)) {
        time = items.pop();
    }
    if items.len() > MAX_ITEMS {
        return None;
    }
    let start = parse_point(start)?.unlocked();
    let end = parse_end(end)?;
    let time = parse_time(time.as_deref()).ok()?;
    let mut items = items.iter().map(|t| parse_item(t)).collect::<Option<Vec<_>>>()?;
    if items.iter().filter(|i| matches!(i, SharedItem::Stop(_))).count() > MAX_STOPS {
        return None;
    }
    // Apelidos: `n<k>` vale para o k-ésimo item, se for uma parada (nas pausas é ignorado).
    for (k, raw) in nicknames {
        if let Some(SharedItem::Stop(point)) = items.get_mut(k.saturating_sub(1)) {
            point.nickname = clean_nickname(raw);
        }
    }
    Some(SharedRoute {
        start,
        end,
        items,
        time,
    })
}

/// Lê uma rota do endereço (caminho `/r/…` ou parâmetros). `None` = não há rota válida.
pub fn parse_shared_route(pathname: &str, search: &str) -> Option<SharedRoute> {
    let segments: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();
    let params: Vec<(String, String)> =
        url::form_urlencoded::parse(search.trim_start_matches('?').as_bytes())
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
    let get = |name: &str| {
        params
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.trim().to_owned())
    };
    let time_param = get("t");
    // Apelidos das paradas (`n1=…`, `n2=…`): extensão dos apps, ignorada pelo site.
    let nicknames: Vec<(usize, String)> = params
        .iter()
        .filter_map(|(k, v)| {
            let n: usize = NICKNAME_KEY.captures(k)?[1].parse().ok()?;
            ((1..=MAX_ITEMS).contains(&n)).then(|| (n, v.clone()))
        })
        .collect();

    if segments.first() == Some(&"r") && segments.len() >= 3 {
        let decoded = segments[1..]
            .iter()
            .map(|s| {
                percent_decode_str(s)
                    .decode_utf8()
                    .ok()
                    .map(|d| d.trim().to_owned())
            })
            .collect::<Option<Vec<_>>>()?;
        return build(&decoded[0], Some(&decoded[1]), decoded[2..].to_vec(), time_param, &nicknames);
    }

    let start = params
        .iter()
        .find(|(k, _)| k == "s")
        .map(|(_, v)| v.clone())
        .filter(|v| !v.is_empty())?;
    // p1, p2… (ou s1, s2…), na ordem do número.
    let mut numbered: Vec<(u32, String)> = params
        .iter()
        .filter_map(|(k, v)| Some((NUMBERED.captures(k)?[1].parse().ok()?, v.trim().to_owned())))
        .collect();
    numbered.sort_by_key(|(n, _)| *n);
    let items = numbered.into_iter().map(|(_, v)| v).collect();
    build(start.trim(), get("e").as_deref(), items, time_param, &nicknames)
}

/// Número com até 5 casas, sem zeros no fim (como `Number(n.toFixed(5))` no JS).
fn fmt5(n: f64) -> String {
    let s = format!("{n:.5}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn point_token(p: &SharedPoint) -> String {
    let mut s = format!("{},{}", fmt5(p.lat), fmt5(p.lng));
    if p.dwell_minutes > 0 {
        s.push_str(&format!("@{}", p.dwell_minutes));
    }
    if p.locked {
        s.push('l');
    }
    if p.arrive_here {
        s.push('c');
    }
    s
}

fn item_token(item: &SharedItem) -> String {
    match item {
        SharedItem::Break { minutes } => format!("b{minutes}"),
        SharedItem::Stop(p) => point_token(p),
    }
}

fn end_token(end: &SharedEnd) -> String {
    match end {
        SharedEnd::None => "-".into(),
        SharedEnd::Start => "s".into(),
        SharedEnd::Point(p) => point_token(&p.unlocked()),
    }
}

fn time_token(time: &SharedTime) -> String {
    let digits: String = time.at.chars().filter(char::is_ascii_digit).take(12).collect();
    let kind = if time.mode == TimeMode::Depart { 'd' } else { 'a' };
    format!("{kind}{digits}")
}

/// Apelidos das paradas como pares `n<k>=<texto codificado>` (k = posição do item, desde 1).
fn nickname_pairs(route: &SharedRoute) -> Vec<String> {
    route
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            SharedItem::Stop(p) => {
                let nick = clean_nickname(p.nickname.as_deref()?)?;
                let enc: String = url::form_urlencoded::byte_serialize(nick.as_bytes()).collect();
                Some(format!("n{}={}", i + 1, enc))
            }
            SharedItem::Break { .. } => None,
        })
        .collect()
}

/// Link no formato de caminho: `/r/início/fim/parada1/…[/hora]`, com `?n<k>=apelido` no fim
/// quando alguma parada tem apelido (o site ignora esses parâmetros).
pub fn shared_path(route: &SharedRoute) -> String {
    let mut parts = vec![point_token(&route.start.unlocked()), end_token(&route.end)];
    parts.extend(route.items.iter().map(item_token));
    if let Some(t) = &route.time {
        parts.push(time_token(t));
    }
    let nicks = nickname_pairs(route);
    let tail = if nicks.is_empty() {
        String::new()
    } else {
        format!("?{}", nicks.join("&"))
    };
    format!("/r/{}{}", parts.join("/"), tail)
}

/// Link no formato de parâmetros: `/?s=…&e=…&p1=…[&t=…]`
///
/// Os valores só têm algarismos, `.`, `,`, `-`, `@` e letras, que podem ir sem
/// codificar (o site gerava o mesmo texto).
pub fn shared_query(route: &SharedRoute) -> String {
    let mut parts = vec![format!("s={}", point_token(&route.start.unlocked()))];
    if route.end != SharedEnd::None {
        parts.push(format!("e={}", end_token(&route.end)));
    }
    for (i, item) in route.items.iter().enumerate() {
        parts.push(format!("p{}={}", i + 1, item_token(item)));
    }
    if let Some(t) = &route.time {
        parts.push(format!("t={}", time_token(t)));
    }
    parts.extend(nickname_pairs(route));
    format!("/?{}", parts.join("&"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(lat: f64, lng: f64, dwell: u32) -> SharedItem {
        SharedItem::Stop(SharedPoint::new(lat, lng, dwell))
    }

    #[test]
    fn le_o_formato_de_caminho() {
        let r = parse_shared_route("/r/38.7075,-9.1364/-/38.72,-9.15@15/b20/38.75,-9.2", "").unwrap();
        assert_eq!(r.start, SharedPoint::new(38.7075, -9.1364, 0));
        assert_eq!(r.end, SharedEnd::None);
        assert_eq!(
            r.items,
            vec![
                stop(38.72, -9.15, 15),
                SharedItem::Break { minutes: 20 },
                stop(38.75, -9.2, 0)
            ]
        );
        assert_eq!(
            parse_shared_route("/r/38.7,-9.1/s/38.72,-9.15", "").unwrap().end,
            SharedEnd::Start
        );
        assert_eq!(
            parse_shared_route("/r/38.7,-9.1/38.8,-9.3/38.72,-9.15", "")
                .unwrap()
                .end,
            SharedEnd::Point(SharedPoint::new(38.8, -9.3, 0))
        );
        // Vírgula codificada também vale.
        assert!(parse_shared_route("/r/38.7%2C-9.1/-/38.72%2C-9.15", "").is_some());
    }

    #[test]
    fn le_o_formato_de_parametros() {
        let r = parse_shared_route("/", "?s=38.7,-9.1&p2=38.75,-9.2&p1=38.72,-9.15").unwrap();
        assert_eq!(r.end, SharedEnd::None);
        assert_eq!(r.items, vec![stop(38.72, -9.15, 0), stop(38.75, -9.2, 0)]);
        assert_eq!(
            parse_shared_route("/", "?s=38.7,-9.1&e=s&s1=38.72,-9.15")
                .unwrap()
                .end,
            SharedEnd::Start
        );
    }

    #[test]
    fn recusa_o_que_nao_e_coordenada_tempo_ou_pausa() {
        let bad = [
            ("/r/38.7,-9.1/-/<script>alert(1)</script>", ""),
            ("/", "?s=38.7,-9.1&p1=%3Cimg%20src=x%20onerror=alert(1)%3E"),
            ("/", "?s=javascript:alert(1)"),
            ("/r/91,0/-/38.72,-9.15", ""),
            ("/r/38.7,-9.1/-/38.72,-9.15@999", ""),
            ("/r/38.7,-9.1/-/b0", ""),
            ("/r/%E0%A4%A/-/1,1", ""),
            ("/", ""),
        ];
        for (path, search) in bad {
            assert_eq!(parse_shared_route(path, search), None, "{path}{search}");
        }
        let many: Vec<String> = (0..21).map(|i| format!("38.{},-9.1", i + 10)).collect();
        assert_eq!(
            parse_shared_route(&format!("/r/38.7,-9.1/-/{}", many.join("/")), ""),
            None
        );
    }

    #[test]
    fn gera_os_dois_formatos_e_volta_a_mesma_rota() {
        let route = parse_shared_route("/r/38.70751,-9.13642/s/38.72,-9.15@15/b20/38.75,-9.2", "").unwrap();
        assert_eq!(
            shared_path(&route),
            "/r/38.70751,-9.13642/s/38.72,-9.15@15/b20/38.75,-9.2"
        );
        let query = shared_query(&route);
        assert_eq!(
            query,
            "/?s=38.70751,-9.13642&e=s&p1=38.72,-9.15@15&p2=b20&p3=38.75,-9.2"
        );
        assert_eq!(parse_shared_route("/", &query[1..]), Some(route));
    }

    #[test]
    fn leva_hora_travas_e_pausas() {
        let route = SharedRoute {
            start: SharedPoint::new(38.7, -9.1, 0),
            end: SharedEnd::Start,
            items: vec![
                SharedItem::Stop(SharedPoint {
                    locked: true,
                    ..SharedPoint::new(38.71, -9.12, 15)
                }),
                SharedItem::Break { minutes: 20 },
                stop(38.72, -9.13, 0),
            ],
            time: Some(SharedTime {
                mode: TimeMode::Arrive,
                at: "2026-11-19T08:30".into(),
            }),
        };
        let path = shared_path(&route);
        assert_eq!(
            path,
            "/r/38.7,-9.1/s/38.71,-9.12@15l/b20/38.72,-9.13/a202611190830"
        );
        assert_eq!(parse_shared_route(&path, ""), Some(route.clone()));
        let q = shared_query(&route);
        assert!(q.contains("t=a202611190830"));
        assert_eq!(parse_shared_route("/", &q[1..]), Some(route));
    }

    fn with_nick(lat: f64, lng: f64, nick: &str) -> SharedItem {
        SharedItem::Stop(SharedPoint {
            nickname: Some(nick.into()),
            ..SharedPoint::new(lat, lng, 10)
        })
    }

    #[test]
    fn apelido_da_parada_vai_no_link_e_volta() {
        let route = SharedRoute {
            start: SharedPoint::new(38.7, -9.1, 0),
            end: SharedEnd::Start,
            items: vec![
                stop(38.71, -9.12, 0),
                SharedItem::Break { minutes: 20 },
                with_nick(38.72, -9.13, "Padaria do Zé & Cia"),
            ],
            time: None,
        };
        let path = shared_path(&route);
        // O trecho de coordenadas continua igual ao do site; o apelido vai à parte (item 3).
        assert!(path.starts_with("/r/38.7,-9.1/s/38.71,-9.12/b20/38.72,-9.13@10"), "{path}");
        assert!(path.contains("?n3=Padaria+do+Z%C3%A9+%26+Cia"), "{path}");
        let (p, q) = path.split_once('?').unwrap();
        assert_eq!(parse_shared_route(p, q), Some(route.clone()));
        // Também em link completo, e no formato de parâmetros.
        let full = format!("https://rotas.arqueirover.de{path}");
        assert_eq!(parse_shared_url(&full), Some(route.clone()));
        let query = shared_query(&route);
        assert!(query.contains("&n3="), "{query}");
        assert_eq!(parse_shared_route("/", &query[1..]), Some(route.clone()));
        // Sem apelido, o link é exatamente o de antes.
        let plain = SharedRoute {
            items: vec![stop(38.71, -9.12, 0)],
            ..route
        };
        assert!(!shared_path(&plain).contains('?'));
    }

    #[test]
    fn apelido_e_limpo_e_nao_vale_em_pausa_nem_fora_dos_itens() {
        assert_eq!(clean_nickname("  Casa   da <b>Ana</b>\n"), Some("Casa da bAna/b".into()));
        assert_eq!(clean_nickname("<>\t "), None);
        assert_eq!(clean_nickname(&"x".repeat(500)).unwrap().chars().count(), MAX_NICKNAME_CHARS);
        // n2 cai numa pausa e n9 não existe: nenhum dos dois muda a rota.
        let r = parse_shared_route("/r/38.7,-9.1/-/38.71,-9.12/b20", "?n2=Pausa&n9=Nada&n1=Primeira").unwrap();
        assert_eq!(r.items[1], SharedItem::Break { minutes: 20 });
        let SharedItem::Stop(p) = &r.items[0] else { panic!() };
        assert_eq!(p.nickname.as_deref(), Some("Primeira"));
    }

    #[test]
    fn recusa_hora_impossivel_e_aceita_sem_hora() {
        assert_eq!(
            parse_shared_route("/r/38.7,-9.1/-/38.71,-9.12/d202602311200", ""),
            None
        );
        assert_eq!(
            parse_shared_route("/r/38.7,-9.1/-/38.71,-9.12/d202602291200", ""),
            None
        );
        assert!(parse_shared_route("/r/38.7,-9.1/-/38.71,-9.12/d202802291200", "").is_some());
        assert_eq!(
            parse_shared_route("/r/38.7,-9.1/-/38.71,-9.12", "").unwrap().time,
            None
        );
    }

    #[test]
    fn hora_de_chegada_numa_parada() {
        let route = SharedRoute {
            start: SharedPoint::new(38.7, -9.1, 0),
            end: SharedEnd::None,
            items: vec![
                stop(38.71, -9.12, 0),
                SharedItem::Stop(SharedPoint {
                    locked: true,
                    arrive_here: true,
                    ..SharedPoint::new(38.72, -9.13, 10)
                }),
            ],
            time: Some(SharedTime {
                mode: TimeMode::Arrive,
                at: "2026-11-20T15:00".into(),
            }),
        };
        let path = shared_path(&route);
        assert_eq!(path, "/r/38.7,-9.1/-/38.71,-9.12/38.72,-9.13@10lc/a202611201500");
        assert_eq!(parse_shared_route(&path, ""), Some(route));
    }

    #[test]
    fn simbolos_antigos_ainda_sao_lidos() {
        let old = parse_shared_route("/r/38.7,-9.1/-/38.72,-9.13@10!^/a202611201500", "");
        let new = parse_shared_route("/r/38.7,-9.1/-/38.72,-9.13@10lc/a202611201500", "");
        assert_eq!(old, new);
        let Some(SharedItem::Stop(p)) = new.unwrap().items.into_iter().next() else {
            panic!()
        };
        assert!(p.locked && p.arrive_here);
    }

    #[test]
    fn reconhece_as_tres_urls_do_app_em_todos_os_formatos() {
        let esperado = parse_shared_route("/r/38.7,-9.1/s/38.72,-9.15", "").unwrap();
        let urls = [
            "https://rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "http://rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "https://www.rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "https://rotas.arqueirover.de/?s=38.7,-9.1&e=s&p1=38.72,-9.15",
            "rotas.arqueirover.de/?s=38.7,-9.1&e=s&p1=38.72,-9.15",
            "rotas://r/38.7,-9.1/s/38.72,-9.15",
            "rotas:///r/38.7,-9.1/s/38.72,-9.15",
            "rotas://rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "rotas://?s=38.7,-9.1&e=s&p1=38.72,-9.15",
            "rotas:///?s=38.7,-9.1&e=s&p1=38.72,-9.15",
            "routes://r/38.7,-9.1/s/38.72,-9.15",
            "routes:///r/38.7,-9.1/s/38.72,-9.15",
            "routes://rotas.arqueirover.de/r/38.7,-9.1/s/38.72,-9.15",
            "routes://?s=38.7,-9.1&e=s&p1=38.72,-9.15",
            "routes:///?s=38.7,-9.1&e=s&p1=38.72,-9.15",
        ];
        for u in urls {
            assert!(is_shared_app_url(u), "deveria reconhecer {u}");
            assert_eq!(parse_shared_url(u).as_ref(), Some(&esperado), "falhou em {u}");
        }
        // Endereços raiz sem rota abrem o app mas não inventam rota.
        for raiz in ["https://rotas.arqueirover.de", "rotas://", "routes://"] {
            assert!(is_shared_app_url(raiz), "{raiz}");
            assert_eq!(parse_shared_url(raiz), None, "{raiz}");
        }
        // Outros domínios e esquemas não são aceitos.
        for estranho in [
            "https://outro.exemplo.com/r/38.7,-9.1/s/38.72,-9.15",
            "https://maps.google.com/?q=38.7,-9.1",
            "javascript:alert(1)",
            "Rua Augusta, Lisboa",
        ] {
            assert!(!is_shared_app_url(estranho), "{estranho}");
            assert_eq!(parse_shared_url(estranho), None, "{estranho}");
        }
    }
}
