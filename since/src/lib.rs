//! Parse a time bound given on a command line into UTC epoch seconds, and format epoch seconds back.

use std::time::{SystemTime, UNIX_EPOCH};

const FORMS: &str = "use a duration back from now (90s, 30m, 5h, 3d, 2w), a date (2026-11-11), \
a date and time (2026-11-11 09:30, 2026-11-11T09:30:15) with an optional offset (Z, +02:00, +0200, SAST), \
or RFC 3339 (2026-11-11T07:30:00Z)";

/// The current time in UTC epoch seconds.
pub fn now_utc() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the system clock is before 1970")
        .as_secs() as i64
}

/// Reads `s` as a duration back from `now_utc`, or as a date and time. A date or time without an offset
/// suffix is read in `default_offset_secs` (7200 for +02:00).
pub fn parse(s: &str, now_utc: i64, default_offset_secs: i32) -> Result<i64, String> {
    let t = s.trim();
    duration(t)
        .map(|secs| now_utc - secs)
        .or_else(|| datetime(t, default_offset_secs))
        .ok_or_else(|| format!("cannot read {s:?} as a time: {FORMS}"))
}

/// `YYYY-MM-DD HH:MM` at the given offset from UTC.
pub fn format(epoch: i64, offset_secs: i32) -> String {
    let (y, m, d, s) = parts(epoch + i64::from(offset_secs));
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", s / 3600, s % 3600 / 60)
}

/// `YYYY-MM-DDTHH:MM:SSZ`, the form `az --start-time` and GitHub's `>=` filters take.
pub fn format_iso_utc(epoch: i64) -> String {
    let (y, m, d, s) = parts(epoch);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s % 3600 / 60,
        s % 60
    )
}

fn parts(local: i64) -> (i64, i64, i64, i64) {
    let (y, m, d) = civil_from_days(local.div_euclid(86_400));
    (y, m, d, local.rem_euclid(86_400))
}

fn duration(t: &str) -> Option<i64> {
    let (num, unit) = t.split_at(t.find(|c: char| !c.is_ascii_digit())?);
    let unit_secs = match unit {
        "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        "w" => 604_800,
        _ => return None,
    };
    num.parse::<i64>().ok()?.checked_mul(unit_secs)
}

fn datetime(t: &str, default_offset: i32) -> Option<i64> {
    let b = t.as_bytes();
    let mut i = 0;
    let year = digits(b, &mut i, 4)?;
    eat(b, &mut i, b'-')?;
    let month = digits(b, &mut i, 2)?;
    eat(b, &mut i, b'-')?;
    let day = digits(b, &mut i, 2)?;
    let (mut hour, mut minute, mut second) = (0, 0, 0);
    if matches!(b.get(i), Some(b' ' | b'T' | b't')) && b.get(i + 1).is_some_and(u8::is_ascii_digit)
    {
        i += 1;
        hour = digits(b, &mut i, 2)?;
        eat(b, &mut i, b':')?;
        minute = digits(b, &mut i, 2)?;
        if eat(b, &mut i, b':').is_some() {
            second = digits(b, &mut i, 2)?;
            if eat(b, &mut i, b'.').is_some() {
                let start = i;
                while b.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                if i == start {
                    return None;
                }
            }
        }
    }
    // Every byte read so far is ASCII, so `i` is a char boundary.
    let offset = offset(t[i..].trim_start(), default_offset)?;
    if !(1..=12).contains(&month)
        || day < 1
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 59
    {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second
            - i64::from(offset),
    )
}

fn offset(rest: &str, default: i32) -> Option<i32> {
    if rest.is_empty() {
        return Some(default);
    }
    if rest.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    if rest.eq_ignore_ascii_case("sast") {
        return Some(7200);
    }
    let sign = match rest.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let (h, m) = match rest.len() {
        6 if rest.as_bytes()[3] == b':' => (two(rest.get(1..3)?)?, two(rest.get(4..6)?)?),
        5 => (two(rest.get(1..3)?)?, two(rest.get(3..5)?)?),
        _ => return None,
    };
    (h <= 23 && m <= 59).then_some(sign * (h * 3600 + m * 60))
}

fn two(s: &str) -> Option<i32> {
    let mut i = 0;
    digits(s.as_bytes(), &mut i, 2)
        .filter(|_| i == s.len())
        .map(|n| n as i32)
}

fn digits(b: &[u8], i: &mut usize, n: usize) -> Option<i64> {
    let run = b.get(*i..*i + n)?;
    if !run.iter().all(u8::is_ascii_digit) {
        return None;
    }
    *i += n;
    Some(run.iter().fold(0, |acc, c| acc * 10 + i64::from(c - b'0')))
}

fn eat(b: &[u8], i: &mut usize, c: u8) -> Option<()> {
    (b.get(*i) == Some(&c)).then(|| *i += 1)
}

fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Howard Hinnant's days_from_civil and civil_from_days (proleptic Gregorian calendar).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_794_382_215; // 2026-11-11T07:30:15Z, from `TZ=UTC date -j -f … +%s`
    const SAST: i32 = 7200;

    fn p(s: &str) -> Result<i64, String> {
        parse(s, NOW, 0)
    }

    #[test]
    fn durations_count_back_from_now() {
        assert_eq!(p("90s"), Ok(NOW - 90));
        assert_eq!(p("30m"), Ok(NOW - 1800));
        assert_eq!(p("5h"), Ok(NOW - 18_000));
        assert_eq!(p("3d"), Ok(NOW - 259_200));
        assert_eq!(p("2w"), Ok(NOW - 1_209_600));
        assert_eq!(p(" 0s "), Ok(NOW));
    }

    #[test]
    fn epochs_match_the_system_date_tool() {
        assert_eq!(p("1970-01-01"), Ok(0));
        assert_eq!(p("2000-03-01"), Ok(951_868_800));
        assert_eq!(p("2024-02-29"), Ok(1_709_164_800));
        assert_eq!(p("2026-11-11"), Ok(1_794_355_200));
        assert_eq!(p("1900-03-01"), Ok(-2_203_891_200));
    }

    #[test]
    fn a_date_is_midnight_in_the_default_offset() {
        assert_eq!(parse("2026-11-11", NOW, SAST), Ok(1_794_355_200 - 7200));
        assert_eq!(parse("2026-11-11 09:30:15", NOW, SAST), Ok(NOW));
    }

    #[test]
    fn every_date_and_time_form_reads_the_same_instant() {
        for s in [
            "2026-11-11T07:30:15Z",
            "2026-11-11t07:30:15z",
            "2026-11-11T07:30:15.123Z",
            "2026-11-11T09:30:15+02:00",
            "2026-11-11 09:30:15+0200",
            "2026-11-11 09:30:15 SAST",
            "2026-11-11T02:30:15-05:00",
            "2026-11-11 07:30:15",
        ] {
            assert_eq!(p(s), Ok(NOW), "{s}");
        }
        assert_eq!(p("2026-11-11 07:30"), Ok(NOW - 15));
        assert_eq!(p("2026-11-11T09:30 SAST"), Ok(NOW - 15));
        assert_eq!(p("2026-11-11 SAST"), Ok(1_794_355_200 - 7200));
        assert_eq!(p("2026-11-11Z"), Ok(1_794_355_200));
    }

    #[test]
    fn leap_years_and_month_ends() {
        assert!(p("2024-02-29").is_ok());
        assert!(p("2000-02-29").is_ok());
        assert!(p("2023-02-29").is_err());
        assert!(p("1900-02-29").is_err());
        assert!(p("2100-02-29").is_err());
        assert!(p("2026-04-30").is_ok());
        assert!(p("2026-04-31").is_err());
        assert!(p("2026-01-32").is_err());
        assert_eq!(
            p("2024-03-01").unwrap() - p("2024-02-28").unwrap(),
            2 * 86_400
        );
        assert_eq!(
            format(p("2026-12-31 23:59").unwrap() + 60, 0),
            "2027-01-01 00:00"
        );
        assert_eq!(
            format(p("2024-02-28 23:30").unwrap() + 3600, 0),
            "2024-02-29 00:30"
        );
    }

    #[test]
    fn format_and_parse_round_trip_over_two_centuries() {
        let first = p("1899-12-01").unwrap() / 86_400;
        for day in first..first + 365 * 202 {
            let epoch = day * 86_400 + 45_240; // 12:34
            assert_eq!(p(&format(epoch, 0)), Ok(epoch), "{}", format(epoch, 0));
        }
    }

    #[test]
    fn format_applies_the_offset() {
        assert_eq!(format(NOW, 0), "2026-11-11 07:30");
        assert_eq!(format(NOW, SAST), "2026-11-11 09:30");
        assert_eq!(format(1_794_355_200, -3600), "2026-11-10 23:00");
        assert_eq!(format(-1, 0), "1969-12-31 23:59");
    }

    #[test]
    fn format_iso_utc_has_seconds_and_z() {
        assert_eq!(format_iso_utc(NOW), "2026-11-11T07:30:15Z");
        assert_eq!(format_iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(p(&format_iso_utc(NOW)), Ok(NOW));
    }

    #[test]
    fn bad_input_is_refused_with_the_accepted_forms() {
        for s in [
            "",
            "yesterday",
            "5y",
            "h",
            "90",
            "99999999999999999w",
            "2026-1-1",
            "2026-13-01",
            "2026-00-10",
            "2026-11-11T",
            "2026-11-11 24:00",
            "2026-11-11 09:60",
            "2026-11-11 09:30:60",
            "2026-11-11 09:30:15.",
            "2026-11-11 09:30+25:00",
            "2026-11-11 09:30+0260",
            "2026-11-11 09:30+2",
            "2026-11-11 09:30 CAT",
            "2026-11-11 09:30+0é0",
            "20261-11-11",
        ] {
            let err = p(s).unwrap_err();
            assert!(
                err.contains("90s, 30m, 5h, 3d, 2w")
                    && err.contains("RFC 3339")
                    && err.contains("SAST"),
                "{s}: {err}"
            );
        }
    }

    #[test]
    fn now_is_after_this_crate_was_written() {
        assert!(now_utc() > NOW);
    }
}
