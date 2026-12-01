//! The denial log on the filesystem (through the seam): a file of JSON
//! lines, each line appended whole in one write with the file opened for
//! appending, so denials of hooks running at once do not interleave.

mod error;

use std::path::Path;

use coded_diagnostic::Diagnostic;
use std::io::Write;

use file_system::{Fs, Open};
use guard_ports::DenialLog;
use os::Mode;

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
    fn append(&self, path: &Path, line: &str) -> Result<(), Box<dyn Diagnostic>> {
        let failed = |e: std::io::Error| {
            Box::new(LogError::AppendFailed {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            }) as Box<dyn Diagnostic>
        };
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            self.fs.create_dir_all(dir, Mode::DIR).map_err(failed)?;
        }
        let mut file = self
            .fs
            .open(path, Open::Append(Mode::FILE))
            .map_err(failed)?;
        // One write of the whole line: with the file opened for appending,
        // lines of hooks running at once do not interleave.
        file.write_all(format!("{line}\n").as_bytes())
            .map_err(failed)
    }

    fn read(&self, path: &Path) -> Result<Option<String>, Box<dyn Diagnostic>> {
        match self.fs.read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Box::new(LogError::ReadFailed {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            })),
        }
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
