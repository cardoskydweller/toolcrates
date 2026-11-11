//! Facts about a pid, read from the kernel. Its start time (`proc_pidinfo`, the start `ps -o lstart` prints)
//! proves that a pid recorded once is the same process later and not a reuse.
//! From fleet's `src/proc.rs` (81ff895: `lstart_utc`, `children`, `args`, `stdout_path`) and machina's `src/proc.rs`
//! (da9a91b: `parent`, `cwd`, `bsdinfo`); machina had copied `start_secs`, `parse_lstart`, `prove` and their tests
//! from fleet.
//!
//! Claude Code's process registry (`~/.claude/sessions/<pid>.json`) records each process's `procStart` as
//! `ps -o lstart=` prints it in the C locale and UTC: `Mon Oct 12 12:48:00 2026` (checked 2026-10-12 on three
//! live entries against `LC_ALL=C TZ=UTC ps -o lstart= -p <pid>`).
//!
//! The kernel readers use macOS's libproc and exist only on macOS. The lstart text functions and `Proof` exist on
//! every target.

#[cfg(target_os = "macos")]
mod kernel;
#[cfg(target_os = "macos")]
pub use kernel::*;

const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `secs` as `ps -o lstart=` prints it in the C locale and UTC: `Mon Oct 12 12:48:00 2026` (`Mon Oct  5 …`
/// for a one-digit day).
pub fn lstart_utc(secs: u64) -> String {
    let s = secs as i64;
    let days = s.div_euclid(86_400);
    let rem = s.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{} {} {:>2} {:02}:{:02}:{:02} {y}",
        DAYS[days.rem_euclid(7) as usize],
        MONTHS[(m - 1) as usize],
        d,
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Reads an `lstart` string (`Mon Oct 12 12:48:00 2026`, any spacing) as UTC seconds since the epoch.
pub fn parse_lstart(s: &str) -> Option<u64> {
    let t: Vec<&str> = s.split_whitespace().collect();
    let [_, mon, day, hms, year] = t.as_slice() else {
        return None;
    };
    let m = MONTHS.iter().position(|x| x == mon)? as i64 + 1;
    let d: i64 = day.parse().ok()?;
    let y: i64 = year.parse().ok()?;
    let mut parts = hms.split(':').map(|p| p.parse::<i64>().ok());
    let (h, mi, se) = (parts.next()??, parts.next()??, parts.next()??);
    if parts.next().is_some() || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let secs = days_from_civil(y, m, d) * 86_400 + h * 3600 + mi * 60 + se;
    u64::try_from(secs).ok()
}

/// What a recorded (pid, start) is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
    /// The same process: alive, and started when the record says.
    Same,
    /// No process has that pid now.
    Gone,
    /// Another process has that pid now (it started at the time given).
    Reused { now_started: u64 },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lstart_reads_and_writes_the_registrys_format() {
        // Registry entries read on this Mac, 2026-10-12, with the process's `startedAt` a few seconds later.
        let secs = parse_lstart("Mon Oct 12 12:48:00 2026").unwrap();
        assert_eq!(secs, 1_791_809_280);
        assert_eq!(lstart_utc(secs), "Mon Oct 12 12:48:00 2026");
        assert_eq!(
            parse_lstart("Sun Oct 11 21:07:59 2026"),
            Some(1_791_752_879)
        );
        // One-digit days: ps pads with a space; either spacing reads the same.
        let five = days_from_civil(2026, 10, 5) as u64 * 86_400 + 9 * 3600;
        assert_eq!(lstart_utc(five), "Mon Oct  5 09:00:00 2026");
        assert_eq!(parse_lstart("Mon Oct  5 09:00:00 2026"), Some(five));
        assert_eq!(parse_lstart("Mon Oct 5 09:00:00 2026"), Some(five));
        assert_eq!(lstart_utc(0), "Thu Jan  1 00:00:00 1970");
        for bad in [
            "",
            "Mon Oct 12 2026",
            "Mon Foo 12 12:48:00 2026",
            "Mon Oct 32 12:48:00 2026",
            "Mon Oct 12 12:48 2026",
        ] {
            assert_eq!(parse_lstart(bad), None, "{bad:?}");
        }
    }
}
