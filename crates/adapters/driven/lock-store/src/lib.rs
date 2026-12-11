//! The lock record on the filesystem (through the seam): `.ltk/locks.yaml`
//! in the project's root. The root is where the rules file the hook found
//! is; with none, the nearest directory above the working directory that
//! holds a record, never past the repository's root.

mod error;

use std::path::{Path, PathBuf};

use coded_diagnostic::Diagnostic;
use file_system::Fs;
use guard_ports::{Located, LockBook};
use test_locks::{LockFile, LOCK_FILE};

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{StoreError, EN_US};

/// The lock records on `fs`.
pub struct FsLockBook<'a> {
    fs: &'a dyn Fs,
}

impl<'a> FsLockBook<'a> {
    pub fn new(fs: &'a dyn Fs) -> FsLockBook<'a> {
        FsLockBook { fs }
    }

    /// The project directory of the rules file at `config`: its own
    /// directory, or the parent of the `.ltk` it is in.
    fn root_of(config: &Path) -> Option<PathBuf> {
        let dir = config.parent()?;
        if dir.file_name().is_some_and(|name| name == ".ltk") {
            dir.parent().map(Path::to_path_buf)
        } else {
            Some(dir.to_path_buf())
        }
    }

    /// The nearest directory from `cwd` up to the repository's root that
    /// holds a lock record. A `.git` of any kind (a worktree's is a file)
    /// ends the search.
    fn recorded_above(&self, cwd: &Path) -> Option<PathBuf> {
        for dir in cwd.ancestors() {
            if self.fs.metadata(&dir.join(LOCK_FILE)).is_ok() {
                return Some(dir.to_path_buf());
            }
            if self.fs.metadata(&dir.join(".git")).is_ok() {
                return None;
            }
        }
        None
    }
}

impl LockBook for FsLockBook<'_> {
    fn locate(&self, config: Option<&str>) -> Option<Located> {
        let cwd = self.fs.cwd().ok()?;
        let root = match config {
            Some(path) => Self::root_of(Path::new(path))?,
            None => self.recorded_above(cwd)?,
        };
        Some(Located {
            root: root.display().to_string(),
            cwd: cwd.display().to_string(),
        })
    }

    fn read(&self, root: &str) -> Result<LockFile, Box<dyn Diagnostic>> {
        let path = Path::new(root).join(LOCK_FILE);
        match self.fs.read_to_string(&path) {
            Ok(text) => LockFile::parse(&text).map_err(|e| Box::new(e) as Box<dyn Diagnostic>),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(LockFile::default()),
            Err(e) => Err(Box::new(StoreError::ReadFailed {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            })),
        }
    }
}
