//! Datas em UTC, sem biblioteca de calendário.

/// Milissegundos desde 1970 (UTC) → `AAAA-MM-DDThh:mm:ss.mmmZ`, como o
/// `toISOString()` do JavaScript.
pub fn iso_utc(epoch_ms: i64) -> String {
    let secs = epoch_ms.div_euclid(1000);
    let ms = epoch_ms.rem_euclid(1000);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);

    // Dias desde 1970 → data civil (algoritmo de Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);

    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{ms:03}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// `AAAA-MM-DDThh:mm:ss[.mmm](Z|±hh:mm)` → milissegundos desde 1970 (UTC), ou `None` se não casar.
pub fn parse_iso_ms(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let num = |from: usize, len: usize| -> Option<i64> {
        let part = text.get(from..from + len)?;
        part.bytes()
            .all(|c| c.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (year, month, day) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    let (hour, minute, second) = (num(11, 2)?, num(14, 2)?, num(17, 2)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let mut i = 19;
    let mut ms = 0;
    if b.get(i) == Some(&b'.') {
        let start = i + 1;
        i = start;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let digits = &text[start..i];
        if digits.is_empty() {
            return None;
        }
        ms = format!("{digits:0<3}")[..3].parse::<i64>().ok()?;
    }
    let offset_minutes = match b.get(i)? {
        b'Z' | b'z' if i + 1 == b.len() => 0,
        sign @ (b'+' | b'-') if i + 6 == b.len() && b[i + 3] == b':' => {
            let value = num(i + 1, 2)? * 60 + num(i + 4, 2)?;
            if *sign == b'-' {
                -value
            } else {
                value
            }
        }
        _ => return None,
    };
    // Data civil → dias desde 1970 (algoritmo de Howard Hinnant).
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + hour * 3600 + minute * 60 + second - offset_minutes * 60) * 1000) + ms)
}

/// Dia da semana em UTC, 0 = domingo (como o `getUTCDay()` do JavaScript).
pub fn utc_weekday(epoch_ms: i64) -> i64 {
    // 1/1/1970 foi uma quinta-feira.
    (epoch_ms.div_euclid(86_400_000) + 4).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_conhecido() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_utc(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
        assert_eq!(iso_utc(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso_utc(-1), "1969-12-31T23:59:59.999Z");
    }

    #[test]
    fn le_datas_iso_com_fracao_e_fuso() {
        assert_eq!(parse_iso_ms("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(parse_iso_ms("2023-11-14T22:13:20.123Z"), Some(1_700_000_000_123));
        assert_eq!(parse_iso_ms("2023-11-14T22:13:20Z"), Some(1_700_000_000_000));
        assert_eq!(parse_iso_ms("2023-11-14T23:13:20+01:00"), Some(1_700_000_000_000));
        assert_eq!(parse_iso_ms("2023-11-14T20:43:20-01:30"), Some(1_700_000_000_000));
        assert_eq!(parse_iso_ms("2000-02-29T00:00:00.5Z"), Some(951_782_400_500));
        // Vai e volta com o formatador.
        for ms in [0, 1_700_000_000_123, 951_782_400_000, -1, 4_102_444_799_999] {
            assert_eq!(parse_iso_ms(&iso_utc(ms)), Some(ms), "{ms}");
        }
        for bad in [
            "",
            "2023-11-14",
            "2023-13-14T22:13:20Z",
            "2023-11-14T25:13:20Z",
            "2023-11-14T22:13:20",
            "2023-11-14T22:13:20.Z",
            "x023-11-14T22:13:20Z",
        ] {
            assert_eq!(parse_iso_ms(bad), None, "{bad}");
        }
    }

    #[test]
    fn dia_da_semana() {
        assert_eq!(utc_weekday(0), 4); // quinta
        assert_eq!(utc_weekday(1_700_000_000_000), 2); // terça, 14/11/2023
        assert_eq!(utc_weekday(-86_400_000), 3); // quarta, 31/12/1969
    }
}

/// Janela de chegada para avisar o cliente: `at_ms` menos e mais `minutes`, cada ponta
/// arredondada para o múltiplo de 5 minutos mais próximo. Os segundos são desprezados, como
/// no horário mostrado na tela (11:43 com 10 min dá 11:35 a 11:55).
pub fn arrival_window(at_ms: i64, minutes: u32) -> (i64, i64) {
    const MINUTE: i64 = 60_000;
    const STEP: i64 = 5 * MINUTE;
    let at = at_ms.div_euclid(MINUTE) * MINUTE;
    let margin = i64::from(minutes.min(180)) * MINUTE;
    let round = |t: i64| (t + STEP / 2).div_euclid(STEP) * STEP;
    (round(at - margin), round(at + margin))
}

#[cfg(test)]
mod window_tests {
    use super::arrival_window;

    #[test]
    fn janela_de_chegada_em_multiplos_de_cinco() {
        let hm = |h: i64, m: i64| (h * 60 + m) * 60_000;
        assert_eq!(arrival_window(hm(11, 43), 10), (hm(11, 35), hm(11, 55)));
        assert_eq!(arrival_window(hm(12, 44) + 59_000, 10), (hm(12, 35), hm(12, 55)));
        assert_eq!(arrival_window(hm(14, 0), 10), (hm(13, 50), hm(14, 10)));
        assert_eq!(arrival_window(hm(9, 2), 0), (hm(9, 0), hm(9, 0)));
    }
}
