//! The lock record on the filesystem (through the seam): `.ltk/locks.yaml`
//! in the project's root. The root is where the rules file the hook found
//! is; with none, the nearest directory above the working directory that
//! holds a record, never past the repository's root.

mod error;

use std::path::{Path, PathBuf};

use coded_diagnostic::Diagnostic;
use file_system::{Fs, Perms};
use guard_ports::{Located, LockBook};
use os::Mode;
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
    /// holds a lock record. A repository root ends the search
    /// ([`rules_config::is_repository_root`], the rule the config search
    /// follows, so a linked worktree is a root).
    fn recorded_above(&self, cwd: &Path) -> Option<PathBuf> {
        for dir in cwd.ancestors() {
            if self.fs.metadata(&dir.join(LOCK_FILE)).is_ok() {
                return Some(dir.to_path_buf());
            }
            if rules_config::is_repository_root(self.fs, dir) {
                return None;
            }
        }
        None
    }
}

/// What `git <args>` printed in `root`.
///
/// # Errors
/// git could not be run, or exited with a failure.
fn git(root: &str, args: &[&str]) -> Result<Vec<u8>, Box<dyn Diagnostic>> {
    let what = format!("git {}", args.join(" "));
    let failed = |ext_err_txt: String| {
        Box::new(StoreError::GitFailed {
            what: what.clone(),
            ext_err_txt,
        }) as Box<dyn Diagnostic>
    };
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| failed(e.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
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

    fn write(&self, root: &str, record: &LockFile) -> Result<(), Box<dyn Diagnostic>> {
        let path = Path::new(root).join(LOCK_FILE);
        let failed = |e: std::io::Error| {
            Box::new(StoreError::WriteFailed {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            }) as Box<dyn Diagnostic>
        };
        if let Some(dir) = path.parent() {
            self.fs.create_dir_all(dir, Mode::DIR).map_err(failed)?;
        }
        self.fs
            .write_atomic(&path, record.render().as_bytes(), Perms::Exact(Mode::FILE))
            .map_err(failed)
    }

    fn content(&self, root: &str, path: &str) -> Result<Option<Vec<u8>>, Box<dyn Diagnostic>> {
        let path = Path::new(root).join(path);
        match self.fs.read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Box::new(StoreError::ReadFailed {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            })),
        }
    }

    fn commit(&self, root: &str, rev: Option<&str>) -> Result<String, Box<dyn Diagnostic>> {
        let named = format!("{}^{{commit}}", rev.unwrap_or("HEAD"));
        let out = git(root, &["rev-parse", "--verify", "--end-of-options", &named])?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    fn changed_in(&self, root: &str, rev: &str) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        let out = git(
            root,
            &[
                "show",
                "-z",
                "--relative",
                "--name-only",
                "--format=",
                "--diff-filter=d",
                "--end-of-options",
                rev,
            ],
        )?;
        Ok(String::from_utf8_lossy(&out)
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect())
    }
}
