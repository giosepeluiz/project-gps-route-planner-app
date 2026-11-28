//! Leitura e formatação de coordenadas geográficas.
//!
//! Port de `src/lib/coordinates.ts` do site (0.8.2). Formatos aceitos por
//! [`parse_coordinates`]:
//! - Decimal:            38.5349409, -9.006521 · 38.5349 -9.0065 · +38.5;-9.0
//! - Decimal (vírgula):  38,5349 -9,0065 · 38,5349; -9,0065
//! - Decimal + hemisf.:  38.5349 N, 9.0065 W · N38.5349 W9.0065 · 38.53°N 9.00°O
//! - DMS:                38°32'05.8"N 9°00'23.5"W · 38° 32′ 5.8″ N, 9° 0′ 23.5″ W
//! - DDM:                38°32.097'N 9°0.391'W
//!
//! Hemisférios em inglês e português: N, S, E/L (leste), W/O (oeste).

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatLng {
    pub lat: f64,
    pub lng: f64,
}

impl LatLng {
    pub const fn new(lat: f64, lng: f64) -> Self {
        Self { lat, lng }
    }

    pub fn is_valid(&self) -> bool {
        self.lat.is_finite() && self.lng.is_finite() && self.lat.abs() <= 90.0 && self.lng.abs() <= 180.0
    }
}

/// Número sem sinal, só com algarismos ASCII (como o `\d` do JavaScript).
const NUM: &str = r"[0-9]+(?:\.[0-9]+)?";

pub(crate) fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("expressão regular válida")
}

static PREFIX_LOC: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^loc:"));
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| re(r"^[(\[{]\s*|\s*[)\]}]$"));
static DEGREE: LazyLock<Regex> = LazyLock::new(|| re(r"[º˚]"));
static DEG_WORD: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bdeg\b"));
static SECONDS: LazyLock<Regex> = LazyLock::new(|| re("(?:''|[″”“˝])"));
static MINUTES: LazyLock<Regex> = LazyLock::new(|| re("[′’‘´`]"));
static SPACES: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static DECIMAL_COMMA: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[+-]?[0-9]+,[0-9]+\s*[;\s]\s*[+-]?[0-9]+,[0-9]+$"));
static DIGIT_COMMA_DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"([0-9]),([0-9])"));
static DECIMAL: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)^([NS])?\s*([+-]?{NUM})\s*°?\s*([NS])?\s*[,;/ ]\s*([EWOL])?\s*([+-]?{NUM})\s*°?\s*([EWOL])?$"
    ))
});
static DECIMAL_REVERSED: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"(?i)^([EWOL])?\s*([+-]?{NUM})\s*°?\s*([EWOL])?\s*[,;/ ]\s*([NS])?\s*([+-]?{NUM})\s*°?\s*([NS])?$"
    ))
});
static DMS_PART: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r#"(?i)([NSEWOL])?\s*([+-])?({NUM})\s*°\s*(?:({NUM})\s*'\s*)?(?:({NUM})\s*"\s*)?([NSEWOL])?"#
    ))
});
static ONLY_SEPARATORS: LazyLock<Regex> = LazyLock::new(|| re(r"^[\s,;/]*$"));

/// Uniformiza símbolos alternativos (′ ″ º ’ ” etc.) para ° ' "
fn normalize(input: &str) -> String {
    let s = input.trim();
    let s = PREFIX_LOC.replace(s, "");
    let s = BRACKETS.replace_all(&s, "");
    let s = DEGREE.replace_all(&s, "°");
    let s = DEG_WORD.replace_all(&s, "°");
    let s = SECONDS.replace_all(&s, "\"");
    let s = MINUTES.replace_all(&s, "'");
    SPACES.replace_all(&s, " ").into_owned()
}

#[derive(Clone, Copy)]
struct Part<'a> {
    value: f64,
    hemi: Option<&'a str>,
}

fn is_lat_hemisphere(h: &str) -> bool {
    h.eq_ignore_ascii_case("N") || h.eq_ignore_ascii_case("S")
}

fn is_negative_hemisphere(h: &str) -> bool {
    ["S", "W", "O"].iter().any(|x| h.eq_ignore_ascii_case(x))
}

fn build(a: Part, b: Part) -> Option<LatLng> {
    let (mut first, mut second) = (a, b);
    // Se vier "longitude, latitude" com hemisférios explícitos, inverte.
    if a.hemi.is_some_and(|h| !is_lat_hemisphere(h)) || b.hemi.is_some_and(is_lat_hemisphere) {
        (first, second) = (b, a);
    }
    if first.hemi.is_some_and(|h| !is_lat_hemisphere(h)) || second.hemi.is_some_and(is_lat_hemisphere) {
        return None;
    }
    let sign = |p: Part| match p.hemi {
        Some(h) if is_negative_hemisphere(h) => -p.value.abs(),
        _ => p.value,
    };
    let result = LatLng::new(sign(first), sign(second));
    result.is_valid().then_some(result)
}

pub(crate) fn number(s: &str) -> f64 {
    s.parse().unwrap_or(f64::NAN)
}

/// Grupo capturado e não vazio.
fn group<'h>(c: &Captures<'h>, i: usize) -> Option<&'h str> {
    c.get(i).map(|m| m.as_str()).filter(|m| !m.is_empty())
}

fn parse_decimal(text: &str) -> Option<LatLng> {
    // Vírgula como separador decimal: "38,5349 -9,0065" ou "38,5349; -9,0065"
    let s = if DECIMAL_COMMA.is_match(text) {
        DIGIT_COMMA_DIGIT.replace_all(text, "$1.$2").into_owned()
    } else {
        text.to_owned()
    };

    let Some(m) = DECIMAL.captures(&s) else {
        // Também aceita "lng, lat" com hemisférios explícitos (ex.: 9.0 W, 38.5 N)
        let r = DECIMAL_REVERSED.captures(&s)?;
        let lng_hemi = group(&r, 1).or(group(&r, 3))?;
        let lat_hemi = group(&r, 4).or(group(&r, 6))?;
        return build(
            Part {
                value: number(&r[5]),
                hemi: Some(lat_hemi),
            },
            Part {
                value: number(&r[2]),
                hemi: Some(lng_hemi),
            },
        );
    };
    if (group(&m, 1).is_some() && group(&m, 3).is_some())
        || (group(&m, 4).is_some() && group(&m, 6).is_some())
    {
        return None;
    }
    build(
        Part {
            value: number(&m[2]),
            hemi: group(&m, 1).or(group(&m, 3)),
        },
        Part {
            value: number(&m[5]),
            hemi: group(&m, 4).or(group(&m, 6)),
        },
    )
}

fn parse_dms(text: &str) -> Option<LatLng> {
    if !text.contains('°') {
        return None;
    }
    let s = DIGIT_COMMA_DIGIT.replace_all(text, "$1.$2").into_owned();
    let mut parts: Vec<Part> = Vec::new();
    let mut rest = s.clone();
    for m in DMS_PART.captures_iter(&s) {
        let hemi_before = group(&m, 1);
        let sign = group(&m, 2);
        let degrees = group(&m, 3)?;
        let (min, sec) = (group(&m, 4), group(&m, 5));
        let hemi_after = group(&m, 6);
        if hemi_before.is_some() && hemi_after.is_some() {
            return None;
        }
        let minutes = min.map_or(0.0, number);
        let seconds = sec.map_or(0.0, number);
        if minutes >= 60.0 || seconds >= 60.0 {
            return None;
        }
        // Graus fracionários não podem ter minutos/segundos.
        if degrees.contains('.') && (min.is_some() || sec.is_some()) {
            return None;
        }
        // Minutos fracionários não podem ter segundos.
        if min.is_some_and(|x| x.contains('.')) && sec.is_some() {
            return None;
        }
        let mut value = number(degrees) + minutes / 60.0 + seconds / 3600.0;
        if sign == Some("-") {
            value = -value;
        }
        parts.push(Part {
            value,
            hemi: hemi_before.or(hemi_after),
        });
        rest = rest.replacen(&m[0], " ", 1);
    }
    if parts.len() != 2 || !ONLY_SEPARATORS.is_match(&rest) {
        return None;
    }
    build(parts[0], parts[1])
}

/// Converte texto livre em coordenadas válidas.
pub fn parse_coordinates(input: &str) -> Option<LatLng> {
    if input.is_empty() || input.chars().count() > 200 {
        return None;
    }
    let s = normalize(input);
    parse_decimal(&s).or_else(|| parse_dms(&s))
}

/// Número com até 6 casas, sem zeros no fim (como `Number(n.toFixed(6))` no JS).
pub fn round6(n: f64) -> String {
    let s = format!("{n:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

/// "38.534941,-9.006521" — formato canônico usado nos links.
pub fn to_param(c: LatLng) -> String {
    format!("{},{}", round6(c.lat), round6(c.lng))
}

/// "38.534941, -9.006521"
pub fn format_decimal(c: LatLng) -> String {
    format!("{}, {}", round6(c.lat), round6(c.lng))
}

fn dms_part(value: f64, pos: char, neg: char) -> String {
    // Arredonda em décimos de segundo ANTES de separar, para nunca gerar 60".
    let tenths = (value.abs() * 36000.0).round() as u64;
    let deg = tenths / 36000;
    let min = (tenths % 36000) / 600;
    let sec = (tenths % 600) as f64 / 10.0;
    let hemi = if value < 0.0 { neg } else { pos };
    format!("{deg}°{min:02}'{sec:04.1}\"{hemi}")
}

/// "38°32'05.8"N 9°00'23.5"W" — mesmo formato exibido pelo Google Maps.
pub fn format_dms(c: LatLng) -> String {
    format!("{} {}", dms_part(c.lat, 'N', 'S'), dms_part(c.lng, 'E', 'W'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(input: &str, lat: f64, lng: f64) {
        let c = parse_coordinates(input).unwrap_or_else(|| panic!("não leu: {input}"));
        assert!((c.lat - lat).abs() < 5e-5, "{input}: lat {}", c.lat);
        assert!((c.lng - lng).abs() < 5e-5, "{input}: lng {}", c.lng);
    }

    #[test]
    fn decimal_com_virgula_espaco_ponto_e_virgula_e_sinal() {
        close("38.5349409, -9.006521", 38.5349409, -9.006521);
        close("38.5349409,-9.006521", 38.5349409, -9.006521);
        close("38.5349 -9.0065", 38.5349, -9.0065);
        close("+38.5;-9.0", 38.5, -9.0);
        close("(38.5, -9.0)", 38.5, -9.0);
    }

    #[test]
    fn decimal_com_virgula_como_separador_decimal() {
        close("38,5349 -9,0065", 38.5349, -9.0065);
        close("38,5349; -9,0065", 38.5349, -9.0065);
    }

    #[test]
    fn decimal_com_hemisferios() {
        close("38.5349 N, 9.0065 W", 38.5349, -9.0065);
        close("N38.5349 W9.0065", 38.5349, -9.0065);
        close("38.53°N 9.00°O", 38.53, -9.0);
        close("23.5 S, 46.6 O", -23.5, -46.6);
        close("9.0065 W, 38.5349 N", 38.5349, -9.0065);
    }

    #[test]
    fn dms_ascii_e_unicode() {
        close(r#"38°32'05.8"N 9°00'23.5"W"#, 38.534944, -9.006528);
        close("38° 32′ 5.8″ N, 9° 0′ 23.5″ W", 38.534944, -9.006528);
        close(r#"40°42'46.08"N, 74°0'21.6"W"#, 40.7128, -74.006);
        close(r#"23º32'51"S 46º38'10"O"#, -23.5475, -46.636111);
    }

    #[test]
    fn ddm() {
        close("38°32.097'N 9°0.391'W", 38.53495, -9.006517);
    }

    #[test]
    fn rejeita_invalidos() {
        for bad in [
            "200,300",
            "91, 10",
            r#"38°61'00"N 9°00'00"W"#,
            "olá mundo",
            "38.5",
            "38.5 N, 9.0 S",
            "",
        ] {
            assert_eq!(parse_coordinates(bad), None, "{bad}");
        }
    }

    #[test]
    fn nunca_gera_60_segundos() {
        assert_eq!(
            format_dms(LatLng::new(40.99999999, -8.99999999)),
            r#"41°00'00.0"N 9°00'00.0"W"#
        );
    }

    #[test]
    fn dms_no_formato_do_google() {
        assert_eq!(
            format_dms(LatLng::new(38.5349409, -9.006521)),
            r#"38°32'05.8"N 9°00'23.5"W"#
        );
    }

    #[test]
    fn parametro_canonico() {
        assert_eq!(
            to_param(LatLng::new(38.5349409, -9.006521)),
            "38.534941,-9.006521"
        );
        assert_eq!(to_param(LatLng::new(38.5, -9.0)), "38.5,-9");
        assert_eq!(round6(-0.0000001), "0");
    }

    #[test]
    fn ida_e_volta_dms() {
        let c = parse_coordinates(&format_dms(LatLng::new(-23.5505, -46.6333))).unwrap();
        assert!((c.lat + 23.5505).abs() < 5e-4);
        assert!((c.lng + 46.6333).abs() < 5e-4);
    }
}
