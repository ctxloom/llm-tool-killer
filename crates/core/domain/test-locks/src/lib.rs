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
pub fn hash(content: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(content);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

/// The file-name shapes of a test file, by language convention.
fn is_test_name(name: &str) -> bool {
    name.ends_with(".test.rs")
        || name.ends_with(".feature")
        || name.ends_with("_test.go")
        || name.ends_with(".test.ts")
        || (name.starts_with("test_") && name.ends_with(".py"))
        || (name.starts_with("gherkin_") && name.ends_with(".rs"))
}

/// Whether `path` is a test file by where it is or what it is called: in a
/// `tests` directory, or named as a test.
fn is_test_path(path: &str) -> bool {
    let mut parts: Vec<&str> = path.split('/').collect();
    let name = parts.pop().unwrap_or_default();
    parts.contains(&"tests") || is_test_name(name)
}

/// Why a path cannot be locked, or nothing when it can.
///
/// # Errors
/// The path is not a test file, or its tests are inline in a production file.
pub fn check_lockable(path: &str, content: &[u8]) -> Result<(), Finding> {
    if is_test_path(path) {
        return Ok(());
    }
    let path = path.to_string();
    let inline = path.ends_with(".rs") && String::from_utf8_lossy(content).contains("#[cfg(test)]");
    Err(if inline {
        Finding::InlineTestModule { path }
    } else {
        Finding::NotATestFile { path }
    })
}

/// The parts of `path` (joined to `cwd` when it is relative) with `.` and
/// `..` resolved, the separators read as `/`.
fn resolved(cwd: &str, path: &str) -> Vec<String> {
    let path = path.replace('\\', "/");
    let joined = if path.starts_with('/') || path.get(1..2) == Some(":") {
        path
    } else {
        format!("{}/{path}", cwd.replace('\\', "/"))
    };
    let mut parts: Vec<String> = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other.to_string()),
        }
    }
    parts
}

/// `path` (as an edit names it, absolute or relative to `cwd`) relative to
/// `root`, with `.` and `..` resolved; none when it is outside `root`.
pub fn relative(root: &str, cwd: &str, path: &str) -> Option<String> {
    let root = resolved("/", root);
    let path = resolved(cwd, path);
    let rest = path.strip_prefix(root.as_slice())?;
    (!rest.is_empty()).then(|| rest.join("/"))
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
