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

    /// `record` as the project's lock record, the `.ltk` directory made when
    /// it is not there.
    ///
    /// # Errors
    /// The record could not be written.
    fn write(&self, root: &str, record: &LockFile) -> Result<(), Box<dyn Diagnostic>>;

    /// The content of `path` (relative to `root`); none when it is no file.
    ///
    /// # Errors
    /// The file exists and could not be read.
    fn content(&self, root: &str, path: &str) -> Result<Option<Vec<u8>>, Box<dyn Diagnostic>>;

    /// The full id of the commit `rev` names (HEAD when none is given).
    ///
    /// # Errors
    /// There is no such commit, or git could not be run.
    fn commit(&self, root: &str, rev: Option<&str>) -> Result<String, Box<dyn Diagnostic>>;

    /// The paths (relative to `root`) the commit `rev` added or changed.
    ///
    /// # Errors
    /// There is no such commit, or git could not be run.
    fn changed_in(&self, root: &str, rev: &str) -> Result<Vec<String>, Box<dyn Diagnostic>>;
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

    fn write(&self, _root: &str, _record: &LockFile) -> Result<(), Box<dyn Diagnostic>> {
        Ok(())
    }

    fn content(&self, _root: &str, _path: &str) -> Result<Option<Vec<u8>>, Box<dyn Diagnostic>> {
        Ok(None)
    }

    fn commit(&self, _root: &str, _rev: Option<&str>) -> Result<String, Box<dyn Diagnostic>> {
        Ok(String::new())
    }

    fn changed_in(&self, _root: &str, _rev: &str) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        Ok(Vec::new())
    }
}
