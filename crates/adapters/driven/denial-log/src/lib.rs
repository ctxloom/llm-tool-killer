//! The denial log on the filesystem (through the seam): a file of JSON
//! lines, each line appended whole in one write with the file opened for
//! appending, so denials of hooks running at once do not interleave.

mod error;

use std::path::Path;

use coded_diagnostic::Diagnostic;
use file_system::Fs;
use guard_ports::DenialLog;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{LogError, EN_US};

/// The denial log, on `fs`.
pub struct FsDenialLog<'a> {
    fs: &'a dyn Fs,
}

impl<'a> FsDenialLog<'a> {
    pub fn new(fs: &'a dyn Fs) -> FsDenialLog<'a> {
        FsDenialLog { fs }
    }
}

impl DenialLog for FsDenialLog<'_> {
    fn append(&self, _path: &Path, _line: &str) -> Result<(), Box<dyn Diagnostic>> {
        let _ = self.fs;
        todo!()
    }

    fn read(&self, _path: &Path) -> Result<Option<String>, Box<dyn Diagnostic>> {
        todo!()
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
