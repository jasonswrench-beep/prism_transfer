//! Calendar arithmetic and ISO text for the model's date units.

use crate::model::{fmt_num, VarType};

pub const DAY: f64 = 86_400.0;
/// Days from 14 October 1582 (SPSS) to 1 January 1970.
pub const SPSS_DAYS: f64 = 141_428.0;
/// Days from 1 January 1960 (Stata and SAS) to 1 January 1970.
pub const DAYS_1960: f64 = 3_653.0;

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

pub fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        4 | 6 | 9 | 11 => 30,
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

/// The largest day number ISO text can show (31 December 9999) and the smallest (1 January of year 0).
const MAX_DAY: f64 = 2_932_896.0;
const MIN_DAY: f64 = -719_528.0;

fn clock(secs: f64) -> String {
    // Seconds since 1582 leave about a millionth of a second in a double, so five decimals are certain.
    let ticks = (secs * 1e5).round() as i64;
    let (s, frac) = (ticks / 100_000, ticks % 100_000);
    let mut out = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    if frac != 0 {
        out.push_str(format!(".{frac:05}").trim_end_matches('0'));
    }
    out
}

/// A number of the given type as ISO text, or as a plain number when it is outside the calendar ISO text covers.
pub fn show(t: VarType, x: f64) -> String {
    match t {
        VarType::Date if (MIN_DAY..=MAX_DAY).contains(&x) => {
            let (y, m, d) = civil_from_days(x.floor() as i64);
            format!("{y:04}-{m:02}-{d:02}")
        }
        VarType::DateTime if (MIN_DAY * DAY..(MAX_DAY + 1.0) * DAY).contains(&x) => {
            let x = (x * 1e5).round() / 1e5;
            let day = (x / DAY).floor();
            let (y, m, d) = civil_from_days(day as i64);
            format!("{y:04}-{m:02}-{d:02}T{}", clock(x - day * DAY))
        }
        VarType::Time if x.abs() < 1e12 => format!("{}{}", if x < 0.0 { "-" } else { "" }, clock(x.abs())),
        _ => fmt_num(x),
    }
}

fn digits(s: &str, min: usize, max: usize) -> Option<i64> {
    if s.len() < min || s.len() > max || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

/// `YYYY-MM-DD` as days since 1970.
pub fn parse_date(s: &str) -> Option<f64> {
    let mut p = s.split('-');
    let (y, m, d) = (digits(p.next()?, 4, 4)?, digits(p.next()?, 2, 2)?, digits(p.next()?, 2, 2)?);
    if p.next().is_some() || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
        return None;
    }
    Some(days_from_civil(y, m, d) as f64)
}

/// `HH:MM`, `HH:MM:SS` or `HH:MM:SS.fff` as seconds; hours may pass 24.
pub fn parse_time(s: &str) -> Option<f64> {
    let (neg, s) = s.strip_prefix('-').map_or((false, s), |r| (true, r));
    let mut p = s.split(':');
    let h = digits(p.next()?, 1, 7)?;
    let m = digits(p.next()?, 2, 2)?;
    let mut secs = 0.0;
    if let Some(t) = p.next() {
        let whole = t.split('.').next()?;
        if digits(whole, 2, 2)? > 59 || t.ends_with('.') || !t.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        secs = t.parse::<f64>().ok()?;
    }
    if p.next().is_some() || m > 59 {
        return None;
    }
    let x = (h * 3600 + m * 60) as f64 + secs;
    Some(if neg { -x } else { x })
}

/// `YYYY-MM-DDTHH:MM:SS`, or with a space for the `T`, with an optional `Z`.
pub fn parse_datetime(s: &str) -> Option<f64> {
    let (d, t) = s.split_once(['T', ' '])?;
    let t = parse_time(t.strip_suffix('Z').unwrap_or(t))?;
    if !(0.0..DAY).contains(&t) {
        return None;
    }
    Some(parse_date(d)? * DAY + t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_text_both_ways() {
        for s in ["1970-01-01", "2026-12-21", "1582-10-14", "0001-01-01", "9999-12-31", "2000-02-29"] {
            assert_eq!(show(VarType::Date, parse_date(s).unwrap()), s);
        }
        assert_eq!(parse_date("1582-10-14"), Some(-SPSS_DAYS));
        assert_eq!(parse_date("1960-01-01"), Some(-DAYS_1960));
        for s in ["2026-12-21T23:59:59", "1969-12-31T00:00:01.5", "1600-01-01T12:30:00.125"] {
            assert_eq!(show(VarType::DateTime, parse_datetime(s).unwrap()), s);
        }
        for s in ["00:00:00", "07:05:09.25", "130:00:00", "-01:30:00"] {
            assert_eq!(show(VarType::Time, parse_time(s).unwrap()), s);
        }
        for bad in ["2026-13-01", "2025-02-29", "21-12-2026", "2026-1-1", ""] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
        assert_eq!(show(VarType::Date, 1e9), "1000000000");
    }
}
