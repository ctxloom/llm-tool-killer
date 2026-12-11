//! The test lock's rules, with no I/O: a lock file's records, the paths a
//! lock may hold, whether an edit of a path is refused, and whether locked
//! content has drifted.

mod error;
mod file;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Finding, EN_US};
pub use file::{Entry, LockFile};

/// Where the lock record lives, relative to the project's root.
pub const LOCK_FILE: &str = ".ltk/locks.yaml";

/// The rule id a refused edit is logged under.
pub const RULE_ID: &str = "test-lock";

/// A content hash, as the lock file records it.
pub fn hash(_content: &[u8]) -> String {
    String::new()
}

/// Why a path cannot be locked, or nothing when it can.
///
/// # Errors
/// The path is not a test file, or its tests are inline in a production file.
pub fn check_lockable(_path: &str, _content: &[u8]) -> Result<(), Finding> {
    Ok(())
}

/// `path` (as an edit names it, absolute or relative to `cwd`) relative to
/// `root`, with `.` and `..` resolved; none when it is outside `root`.
pub fn relative(_root: &str, _cwd: &str, _path: &str) -> Option<String> {
    None
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
