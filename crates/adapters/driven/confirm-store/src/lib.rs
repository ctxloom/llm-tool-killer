//! The confirm store: the overrides armed and not yet spent, in
//! `state.json` beside the resolved config, in Go ltk 0.7's format.
//!
//! Hook runs overlap (an agent issues parallel tool calls), and Go's store
//! was a read-modify-write of the whole map, so a run holding an older
//! snapshot wrote back an override another had just spent: an unrelated
//! denial resurrected it and the next repeat was allowed with no fresh
//! denial and no fresh delay (a lost clear fails OPEN). Here every
//! transaction is one atomic read-merge-write of the ONE key it concerns:
//! under an advisory lock on the state file itself (rust-support's
//! `file-lock`, which locks the file again when an atomic write has
//! replaced the one it held, so nothing is left beside it for `git status`
//! to show) the file is read afresh, the key's step is applied to what is there now, the
//! expired entries are pruned, and the file is written atomically. No run
//! can write back what another spent or lose what another armed.
//!
//! A store that cannot be read, decoded, written or locked never changes
//! the decision: the step still runs once (with no band where none could be
//! read), and the trouble is returned, to be said on stderr.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use coded_diagnostic::Diagnostic;
use confirm_policy::Band;
use file_lock::{lock, lock_within, LockError, LOCK_WAIT};
use file_system::{Fs, Perms};
use guard_ports::{Change, ConfirmStore, ConfirmStores};
use os::Mode;

mod error;
mod format;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Trouble, EN_US};
pub use format::{read, write, Pending};

/// What a lock attempt does while another run holds the lock, between
/// tries: wait, or give up with a refusal. The default waits [`LOCK_WAIT`];
/// a test injects its own, which is how an interleaving is forced instead
/// of waited for.
pub type Pause = Arc<dyn Fn() -> Result<(), LockError> + Send + Sync>;

/// The store at `path` (the state file), on `fs`.
pub struct FsConfirmStore<'a> {
    fs: &'a dyn Fs,
    path: PathBuf,
    pause: Option<Pause>,
}

impl<'a> FsConfirmStore<'a> {
    pub fn new(fs: &'a dyn Fs, path: impl Into<PathBuf>) -> FsConfirmStore<'a> {
        FsConfirmStore {
            fs,
            path: path.into(),
            pause: None,
        }
    }

    /// The same store pausing between lock attempts as `pause` says.
    pub fn pausing(mut self, pause: Pause) -> FsConfirmStore<'a> {
        self.pause = Some(pause);
        self
    }

    /// The state file as the system's absolute path (a lock path must be).
    fn absolute(&self) -> Result<PathBuf, String> {
        if self.path.is_absolute() {
            return Ok(self.path.clone());
        }
        let cwd = self.fs.cwd().map_err(|e| e.to_string())?;
        Ok(cwd.join(&self.path))
    }

    fn shown(&self) -> String {
        self.path.display().to_string()
    }

    /// The bands held, and what went wrong reading them: an absent file is
    /// the ordinary first run, not a trouble.
    fn held(&self, path: &Path, troubles: &mut Vec<Box<dyn Diagnostic>>) -> Pending {
        let text = match self.fs.read(path) {
            // Taking the lock makes the file when there is none: an empty
            // file is no state yet, not a corrupt one.
            Ok(bytes) if bytes.is_empty() => return Pending::new(),
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(e) if e.kind() == ErrorKind::NotFound => return Pending::new(),
            Err(e) => {
                troubles.push(Box::new(Trouble::Unreadable {
                    path: self.shown(),
                    detail: e.to_string(),
                }));
                return Pending::new();
            }
        };
        format::read(&text).unwrap_or_else(|detail| {
            troubles.push(Box::new(Trouble::Corrupt {
                path: self.shown(),
                detail,
            }));
            Pending::new()
        })
    }

    fn save(&self, path: &Path, pending: &Pending) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            self.fs
                .create_dir_all(dir, Mode::DIR)
                .map_err(|e| e.to_string())?;
        }
        self.fs
            .write_atomic(
                path,
                format::write(pending).as_bytes(),
                Perms::Exact(Mode::FILE),
            )
            .map_err(|e| e.to_string())
    }
}

/// The stores of one filesystem, one for each state file.
pub struct FsConfirmStores<'a>(pub &'a dyn Fs);

impl ConfirmStores for FsConfirmStores<'_> {
    fn at(&self, state_path: &str) -> Box<dyn ConfirmStore + '_> {
        Box::new(FsConfirmStore::new(self.0, state_path))
    }
}

impl ConfirmStore for FsConfirmStore<'_> {
    fn transact(
        &self,
        key: &str,
        now: i64,
        step: &mut dyn FnMut(Option<Band>) -> Change,
    ) -> Vec<Box<dyn Diagnostic>> {
        let mut troubles: Vec<Box<dyn Diagnostic>> = Vec::new();
        let unlocked = |detail: String| -> Box<dyn Diagnostic> {
            Box::new(Trouble::Unlocked {
                path: self.shown(),
                detail,
            })
        };
        let path = match self.absolute() {
            Ok(path) => path,
            Err(detail) => {
                step(None);
                troubles.push(unlocked(detail));
                return troubles;
            }
        };
        let locked = match &self.pause {
            Some(pause) => lock(self.fs, &path, &mut || pause()),
            None => lock_within(self.fs, &path, LOCK_WAIT),
        };
        // Held until this returns.
        let _held = match locked {
            Ok(held) => held,
            Err(e) => {
                step(None);
                troubles.push(unlocked(e.to_string()));
                return troubles;
            }
        };
        let mut pending = self.held(&path, &mut troubles);
        match step(pending.get(key).copied()) {
            Change::Keep => {}
            change => {
                match change {
                    Change::Set(band) => {
                        pending.insert(key.to_string(), band);
                    }
                    _ => {
                        pending.remove(key);
                    }
                }
                pending.retain(|_, band| band.live(now));
                if let Err(detail) = self.save(&path, &pending) {
                    troubles.push(Box::new(Trouble::Unwritable {
                        path: self.shown(),
                        detail,
                    }));
                }
            }
        }
        troubles
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
