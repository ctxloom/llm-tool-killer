//! .gitmodules found ([`submodule_paths`]) and read ([`parse`]), for the
//! `@submodules` path rules, as Go ltk 0.7's `scm` package finds and reads
//! it.
//!
//! - **Finding:** the start directory, then each ancestor, each tried for
//!   a `.gitmodules`; the walk stops at the first directory whose `.git`
//!   git itself would take as a working tree's root: a directory, or a
//!   gitfile (`gitdir: ...`, a submodule's or a linked worktree's). A
//!   parent repository's `.gitmodules` names the parent's submodules, by
//!   paths relative to it, so it is never read from inside an inner tree.
//!   (The config search is looser, stopping only at a `.git` directory,
//!   so a superproject's rules reach into its submodules; its submodule
//!   paths must not.)
//! - **Failing loud:** "there are no submodules" and "I could not find
//!   out" are different answers. A `.gitmodules` that exists and cannot be
//!   read, a `.git` that cannot be looked at, a `.git` that is neither a
//!   directory nor a gitfile, and an empty start directory are each an
//!   error, never the empty answer that leaves an `@submodules` rule
//!   guarding nothing.
//! - **Reading:** git-config's own reading of `submodule.<name>.path`: a
//!   `path` key counts only inside a `[submodule ...]` section (names
//!   case-insensitive, quoted or dotted subsections, a key on the header's
//!   own line); its value with `;` and `#` comments, `"` quoting and `\`
//!   escapes decoded.

use std::io;
use std::path::Path;

use file_system::Fs;

mod error;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{LookupError, EN_US};

/// The submodule paths the nearest `.gitmodules` at or above `start`
/// declares, as written; empty when there is none, or it declares none.
pub fn submodule_paths(fs: &dyn Fs, start: &Path) -> Result<Vec<String>, LookupError> {
    let _ = (fs, start, io::ErrorKind::NotFound);
    unimplemented!("S2 red")
}

/// The `submodule.<name>.path` values of a `.gitmodules` document, in
/// order.
pub fn parse(content: &str) -> Vec<String> {
    let _ = content;
    unimplemented!("S2 red")
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
