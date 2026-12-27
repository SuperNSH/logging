#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

use crate::options::Rotation;

const SECS_PER_MINUTE: i64 = 60;
const SECS_PER_HOUR: i64 = 60 * SECS_PER_MINUTE;
const SECS_PER_DAY: i64 = 24 * SECS_PER_HOUR;
const LEVELS: [&str; 4] = ["debug ", "info ", "warning ", "error "];

pub(crate) const HEAD_BYTES: usize = 16;

pub(crate) struct Parsed {
    pub(crate) stamp: Option<String>,
    pub(crate) roll: u32,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn unix_seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |passed| passed.as_secs() as i64)
}

pub(crate) fn stamp(rotation: Rotation, secs: i64) -> Option<String> {
    let (year, month, day) = civil_from_days(secs.div_euclid(SECS_PER_DAY));
    let date = format!("{year:04}-{month:02}-{day:02}");
    let time_of_day = secs.rem_euclid(SECS_PER_DAY);
    let hour = time_of_day / SECS_PER_HOUR;
    let minute = time_of_day / SECS_PER_MINUTE % SECS_PER_MINUTE;
    match rotation {
        Rotation::Never => None,
        Rotation::Daily => Some(date),
        Rotation::Hourly => Some(format!("{date}-{hour:02}")),
        Rotation::Minutely => Some(format!("{date}-{hour:02}-{minute:02}")),
    }
}

pub(crate) fn file_name(prefix: &str, stamp: Option<&str>, roll: u32) -> String {
    let mut name = prefix.to_owned();
    if let Some(stamp) = stamp {
        name.push('.');
        name.push_str(stamp);
    }
    if roll > 0 {
        name.push('.');
        name.push_str(&roll.to_string());
    }
    name
}

pub(crate) fn parse(prefix: &str, name: &str) -> Option<Parsed> {
    if name == prefix {
        return Some(Parsed {
            stamp: None,
            roll: 0,
        });
    }
    let rest = name.strip_prefix(prefix)?.strip_prefix('.')?;
    let (stamp, roll) = match rest.split_once('.') {
        Some((stamp, roll)) => (Some(stamp), parse_roll(roll)?),
        None => match parse_roll(rest) {
            Some(roll) => (None, roll),
            None => (Some(rest), 0),
        },
    };
    if stamp.is_some_and(|stamp| !is_stamp(stamp)) {
        return None;
    }
    Some(Parsed {
        stamp: stamp.map(str::to_owned),
        roll,
    })
}

fn parse_roll(text: &str) -> Option<u32> {
    if text.starts_with('0') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn is_stamp(text: &str) -> bool {
    let widths: Vec<usize> = text
        .split('-')
        .map(|part| {
            if part.bytes().all(|byte| byte.is_ascii_digit()) {
                part.len()
            } else {
                0
            }
        })
        .collect();
    matches!(
        widths.as_slice(),
        [4, 2, 2] | [4, 2, 2, 2] | [4, 2, 2, 2, 2]
    )
}

pub(crate) fn written_here(head: &[u8]) -> bool {
    LEVELS.iter().any(|level| {
        head.strip_prefix(level.as_bytes())
            .is_some_and(|rest| rest.first().is_none_or(u8::is_ascii_digit))
    })
}

pub(crate) fn is_single_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\', ':', '\0'])
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_pattern = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_pattern + 2) / 5 + 1;
    let month = if month_pattern < 10 {
        month_pattern + 3
    } else {
        month_pattern - 9
    };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name_at(rotation: Rotation, secs: i64) -> String {
        file_name("log", stamp(rotation, secs).as_deref(), 0)
    }

    #[test]
    fn interval_names_spell_dates_as_tracing_appender_did() {
        assert_eq!(name_at(Rotation::Never, 0), "log");
        assert_eq!(name_at(Rotation::Daily, 0), "log.1970-01-01");
        assert_eq!(name_at(Rotation::Hourly, 0), "log.1970-01-01-00");
        assert_eq!(name_at(Rotation::Minutely, 0), "log.1970-01-01-00-00");
        assert_eq!(
            name_at(Rotation::Minutely, 1_582_981_500),
            "log.2020-02-29-13-05"
        );
        assert_eq!(
            name_at(Rotation::Hourly, 1_582_981_500),
            "log.2020-02-29-13"
        );
    }

    #[test]
    fn february_twenty_ninth_exists_only_in_leap_years() {
        assert_eq!(name_at(Rotation::Daily, 951_782_400), "log.2000-02-29");
        assert_eq!(name_at(Rotation::Daily, 4_107_456_000), "log.2100-02-28");
        assert_eq!(name_at(Rotation::Daily, 4_107_542_400), "log.2100-03-01");
    }

    #[test]
    fn only_this_loggers_names_parse() {
        for name in [
            "log",
            "log.1",
            "log.42",
            "log.2026-11-09",
            "log.2026-11-09.3",
            "log.2026-11-09-12",
            "log.2026-11-09-12-05.1",
        ] {
            assert!(parse("log", name).is_some(), "{name}");
        }
        for name in [
            "",
            "lo",
            "logs",
            "log.",
            "log.0",
            "log.01",
            "log.backup",
            "log.2026-11-09.bak",
            "log.2026-1-09",
            "log.2026-11-09.1.2",
            "audit.2026-11-09",
            "app.1.log",
        ] {
            assert!(parse("log", name).is_none(), "{name}");
        }
    }

    #[test]
    fn a_log_line_marks_a_file_as_written_here() {
        for head in ["info 1791 x", "debug 0", "warning 1", "error 2", "info "] {
            assert!(written_here(head.as_bytes()), "{head}");
        }
        for head in ["", "inf", "info x", "not written here", "{\"a\":1}"] {
            assert!(!written_here(head.as_bytes()), "{head}");
        }
    }
}
