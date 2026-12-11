//! The test lock's port: where a project's lock record is found and read.

use coded_diagnostic::Diagnostic;
use test_locks::LockFile;

/// The project a lock record belongs to, as the working directory finds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Located {
    /// The directory the record's paths are relative to: the one holding
    /// `.ltk`.
    pub root: String,
    /// The working directory an edit's relative path is read from.
    pub cwd: String,
}

/// Where the lock records are kept.
pub trait LockBook {
    /// The project a lock record belongs to: the one `config` (the rules
    /// file the hook resolved) is in, else the nearest one above the working
    /// directory that holds a lock record; none when there is neither.
    fn locate(&self, config: Option<&str>) -> Option<Located>;

    /// The record of the project at `root`; empty when it has none.
    ///
    /// # Errors
    /// The record exists and could not be read, or is no lock record.
    fn read(&self, root: &str) -> Result<LockFile, Box<dyn Diagnostic>>;
}

/// A book with no project: nothing is locked.
pub struct NoLocks;

impl LockBook for NoLocks {
    fn locate(&self, _config: Option<&str>) -> Option<Located> {
        None
    }

    fn read(&self, _root: &str) -> Result<LockFile, Box<dyn Diagnostic>> {
        Ok(LockFile::default())
    }
}
