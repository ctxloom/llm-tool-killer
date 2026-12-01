//! The denial log: with `defaults.log_denials` on, each denial is appended
//! as one JSON line to `.ltk/denials.jsonl` beside the state file, and
//! `ltk log` reads the lines back. The command is masked (`secret-mask`:
//! what looks like a random token is not recorded) and cut at
//! [`COMMAND_CHARS`] characters. A failure to log never changes the
//! decision: the answer is the same, with one note.

use std::path::{Path, PathBuf};

use guard_ports::{Clock, DenialLog};
use serde::{Deserialize, Serialize};

use crate::Refused;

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
pub fn log_path(_config_path: Option<&str>) -> PathBuf {
    todo!()
}

/// `text` with what looks like a secret masked, then cut at
/// [`COMMAND_CHARS`] characters.
pub fn masked_and_cut(_text: &str) -> String {
    todo!()
}

/// `seconds` since the epoch as `2026-12-01T10:00:00Z`.
pub fn rfc3339(_seconds: u64) -> String {
    todo!()
}

/// A time written as RFC 3339 (`Z` or an offset) or as a date (midnight UTC),
/// in seconds since the epoch.
pub fn parse_time(_text: &str) -> Option<u64> {
    todo!()
}

/// Append `record` at `path`.
pub fn append_denial(
    _denials: &Denials<'_>,
    _path: &Path,
    _record: &DenialRecord,
) -> Result<(), Box<dyn coded_diagnostic::Diagnostic>> {
    todo!()
}

/// The denials of the log of the config at `config_path`, from `since`
/// (a time, as [`parse_time`] reads it) on.
///
/// # Errors
/// `since` is no time, or the log cannot be read.
pub fn read_log(
    _log: &dyn DenialLog,
    _config_path: Option<&str>,
    _since: Option<&str>,
) -> Result<LogAnswer, Refused> {
    Ok(LogAnswer {
        format: FORMAT,
        denials: Vec::new(),
        skipped: 0,
    })
}

#[cfg(test)]
#[path = "denials.test.rs"]
mod tests;
