//! The denial log: with `defaults.log_denials` on, each denial is appended
//! as one JSON line to `.ltk/denials.jsonl` beside the state file, and
//! `ltk log` reads the lines back. The command is masked (`secret-mask`:
//! what looks like a random token is not recorded) and cut at
//! [`COMMAND_CHARS`] characters. A failure to log never changes the
//! decision: the answer is the same, with one note.

use std::path::{Path, PathBuf};

use guard_ports::{Clock, DenialLog};
use serde::{Deserialize, Serialize};

use coded_diagnostic::Diagnostic;

use crate::{DenialNotLogged, Refused, UnknownTime};

/// What a decision appends its denial with.
#[derive(Copy, Clone)]
pub struct Denials<'a> {
    pub log: &'a dyn DenialLog,
    pub clock: &'a dyn Clock,
}

/// How many characters of the command are recorded.
pub const COMMAND_CHARS: usize = 200;

/// The answer's format generation.
pub const FORMAT: u32 = 1;

/// One denial, as the log holds it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DenialRecord {
    /// When, in UTC: `2026-12-01T10:00:00Z`.
    pub time: String,
    /// The rule that denied; none when no rule did (a command that could not
    /// be analyzed, under `on_parse_error: deny`).
    pub rule_id: Option<String>,
    /// `command` or `path`.
    pub kind: String,
    /// `deny`.
    pub decision: String,
    /// The dialect a command was parsed as; none for a file edit.
    pub shell: Option<String>,
    /// The command, masked and cut; for a file edit, the path.
    pub command: String,
}

/// The answer of `ltk log`.
#[derive(Serialize, Debug, PartialEq)]
pub struct LogAnswer {
    pub format: u32,
    pub denials: Vec<DenialRecord>,
    /// Lines of the log that are no denial, which are left out.
    pub skipped: usize,
}

/// Where the denial log of the config at `config_path` is: in the `.ltk`
/// directory of the state file, next to the config when it lives in one,
/// else in a `.ltk/` beside the config file.
pub fn log_path(config_path: Option<&str>) -> PathBuf {
    let file = "denials.jsonl";
    let Some(config) = config_path else {
        return Path::new(".ltk").join(file);
    };
    let dir = Path::new(config).parent().unwrap_or(Path::new(""));
    if dir.file_name().is_some_and(|name| name == ".ltk") {
        dir.join(file)
    } else {
        dir.join(".ltk").join(file)
    }
}

/// `text` with what looks like a secret masked, then cut at
/// [`COMMAND_CHARS`] characters. Masked first: a secret the cut would
/// have halved is not left half there.
pub fn masked_and_cut(text: &str) -> String {
    secret_mask::mask(text)
        .text
        .chars()
        .take(COMMAND_CHARS)
        .collect()
}

/// Days from 1970-01-01 to the civil date, proleptic Gregorian (Hinnant's
/// days_from_civil).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date of a day count from 1970-01-01 (Hinnant's civil_from_days).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// `seconds` since the epoch as `2026-12-01T10:00:00Z`.
pub fn rfc3339(seconds: u64) -> String {
    let seconds = i64::try_from(seconds).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let of_day = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60
    )
}

/// The number `text` is, of exactly `digits` digits.
fn digits(text: &str, digits: usize) -> Option<i64> {
    (text.len() == digits && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// A date `YYYY-MM-DD` as days from the epoch, when it is one.
fn date(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
    let (year, month, day) = (
        digits(parts.next()?, 4)?,
        digits(parts.next()?, 2)?,
        digits(parts.next()?, 2)?,
    );
    if parts.next().is_some() || !(1..=12).contains(&month) || day < 1 {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let longest = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    (day <= longest).then(|| days_from_civil(year, month, day))
}

/// A time written as RFC 3339 (`Z` or an offset) or as a date (midnight UTC),
/// in seconds since the epoch.
pub fn parse_time(text: &str) -> Option<u64> {
    let seconds = match text.split_once('T') {
        None => date(text)? * 86_400,
        Some((day, clock)) => {
            let (clock, offset) = if let Some(clock) = clock.strip_suffix('Z') {
                (clock, 0)
            } else {
                let at = clock.rfind(['+', '-'])?;
                let (clock, zone) = clock.split_at(at);
                let sign = if zone.starts_with('-') { -1 } else { 1 };
                let (hours, minutes) = zone[1..].split_once(':')?;
                let (hours, minutes) = (digits(hours, 2)?, digits(minutes, 2)?);
                if hours > 23 || minutes > 59 {
                    return None;
                }
                (clock, sign * (hours * 3_600 + minutes * 60))
            };
            let mut parts = clock.split(':');
            let (hour, minute, second) = (
                digits(parts.next()?, 2)?,
                digits(parts.next()?, 2)?,
                digits(parts.next()?, 2)?,
            );
            if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
                return None;
            }
            date(day)? * 86_400 + hour * 3_600 + minute * 60 + second - offset
        }
    };
    u64::try_from(seconds).ok()
}

/// Append `record` at `path`.
pub fn append_denial(
    denials: &Denials<'_>,
    path: &Path,
    record: &DenialRecord,
) -> Result<(), Box<dyn Diagnostic>> {
    let line = serde_json::to_string(record).map_err(|e| {
        Box::new(DenialNotLogged {
            detail: e.to_string(),
        }) as Box<dyn Diagnostic>
    })?;
    denials.log.append(path, &line)
}

/// The denials of the log of the config at `config_path`, from `since`
/// (a time, as [`parse_time`] reads it) on.
///
/// # Errors
/// `since` is no time, or the log cannot be read.
pub fn read_log(
    log: &dyn DenialLog,
    config_path: Option<&str>,
    since: Option<&str>,
) -> Result<LogAnswer, Refused> {
    let from = match since {
        None => None,
        Some(text) => Some(parse_time(text).ok_or_else(|| {
            Refused::Declined(Box::new(UnknownTime {
                value: text.to_string(),
            }))
        })?),
    };
    let held = log.read(&log_path(config_path)).map_err(Refused::Failed)?;
    let mut answer = LogAnswer {
        format: FORMAT,
        denials: Vec::new(),
        skipped: 0,
    };
    for line in held
        .iter()
        .flat_map(|text| text.lines())
        .filter(|l| !l.trim().is_empty())
    {
        match serde_json::from_str::<DenialRecord>(line) {
            Ok(record) => match (from, parse_time(&record.time)) {
                (None, _) => answer.denials.push(record),
                (Some(from), Some(at)) if at >= from => answer.denials.push(record),
                (Some(_), Some(_)) => {}
                (Some(_), None) => answer.skipped += 1,
            },
            Err(_) => answer.skipped += 1,
        }
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "denials.test.rs"]
mod tests;
