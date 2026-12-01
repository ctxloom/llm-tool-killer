//! The denial log's ports: where a denial is appended and read back, and the
//! time it is recorded at.

use std::path::Path;

use coded_diagnostic::Diagnostic;

/// The time, as the denial log stamps a line.
pub trait Clock {
    /// Seconds since 1970-01-01T00:00:00Z.
    fn now_seconds(&self) -> u64;
}

/// The denial log: a file of JSON lines, one for each denial.
pub trait DenialLog {
    /// `line` (one JSON object, no newline) appended to the log at `path`,
    /// the log and its directory made when they are not there.
    ///
    /// # Errors
    /// The line could not be appended.
    fn append(&self, path: &Path, line: &str) -> Result<(), Box<dyn Diagnostic>>;

    /// The whole log at `path`; none when there is none.
    ///
    /// # Errors
    /// The log exists and could not be read.
    fn read(&self, path: &Path) -> Result<Option<String>, Box<dyn Diagnostic>>;
}

/// A log that is nowhere: nothing is kept, nothing is read.
pub struct NoDenialLog;

impl DenialLog for NoDenialLog {
    fn append(&self, _path: &Path, _line: &str) -> Result<(), Box<dyn Diagnostic>> {
        Ok(())
    }

    fn read(&self, _path: &Path) -> Result<Option<String>, Box<dyn Diagnostic>> {
        Ok(None)
    }
}

/// A clock that is always the epoch, for a wiring that logs nothing.
pub struct EpochClock;

impl Clock for EpochClock {
    fn now_seconds(&self) -> u64 {
        0
    }
}
