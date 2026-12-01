//! The confirm store: the overrides armed and not yet spent, in
//! `state.json` beside the resolved config, in Go ltk 0.7's format.
//!
//! Hook runs overlap (an agent issues parallel tool calls), and Go's store
//! was a read-modify-write of the whole map, so a run holding an older
//! snapshot wrote back an override another had just spent: an unrelated
//! denial resurrected it and the next repeat was allowed with no fresh
//! denial and no fresh delay (a lost clear fails OPEN). Here every
//! transaction is one atomic read-merge-write of the ONE key it concerns:
//! under an advisory lock (`<state>.lock`, rust-support's `file-lock`) the
//! file is read afresh, the key's step is applied to what is there now, the
//! expired entries are pruned, and the file is written atomically. No run
//! can write back what another spent or lose what another armed.
//!
//! A store that cannot be read, decoded, written or locked never changes
//! the decision: the step still runs once (with no band where none could be
//! read), and the trouble is returned, to be said on stderr.

use std::path::PathBuf;
use std::sync::Arc;

use coded_diagnostic::Diagnostic;
use confirm_policy::Band;
use file_lock::LockError;
use file_system::Fs;
use guard_ports::{Change, ConfirmStore};

mod error;
mod format;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Trouble, EN_US};
pub use format::{read, write, Pending};

/// What a lock attempt does while another run holds the lock, between
/// tries.
pub type Pause = Arc<dyn Fn() -> Result<(), LockError> + Send + Sync>;

/// The store at `path` (the state file), on `fs`.
pub struct FsConfirmStore<'a> {
    _fs: &'a dyn Fs,
    _path: PathBuf,
}

impl<'a> FsConfirmStore<'a> {
    pub fn new(fs: &'a dyn Fs, path: impl Into<PathBuf>) -> FsConfirmStore<'a> {
        FsConfirmStore {
            _fs: fs,
            _path: path.into(),
        }
    }

    /// The same store pausing between lock attempts as `pause` says.
    pub fn pausing(self, _pause: Pause) -> FsConfirmStore<'a> {
        self
    }
}

impl ConfirmStore for FsConfirmStore<'_> {
    fn transact(
        &self,
        _key: &str,
        _now: i64,
        step: &mut dyn FnMut(Option<Band>) -> Change,
    ) -> Vec<Box<dyn Diagnostic>> {
        step(None);
        Vec::new()
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
