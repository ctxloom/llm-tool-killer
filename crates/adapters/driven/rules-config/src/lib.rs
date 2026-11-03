//! The rules source: the config found ([`discover`]) and read ([`read`],
//! [`parse`]) as Go ltk 0.7 finds and reads it, through the one reader,
//! angzarr-yaml (owner ruling, 2026-10-31: strict, no keep-unknown mode).
//!
//! - **Finding:** the working directory, then each ancestor, up to and
//!   including the first holding a `.git` *directory* (a `.git` file, a
//!   worktree's or a submodule's, is passed), each tried for
//!   [`SEARCHED`]'s names in order; the nearest wins. None found: the
//!   built-in allow-all config, which the edges disclose with [`NoConfig`].
//! - **Reading:** the kind [`KIND`], stamped `schema_version`, current 1
//!   and no migration steps, read to the config-versioning rule: an
//!   unstamped file (empty and comment-only ones included) is the oldest
//!   generation, so with no steps it reads as current, where Go refuses it
//!   (a listed divergence). `version: 1`, the old stamp, is no legacy key
//!   (ruling L13): such a file is refused, as Go refuses it, for its
//!   unknown key. A stamp of 0, above 1, or not an integer is refused.
//! - **The removed forms** (`unless_arg_contains`, `min_operands`,
//!   `match.path` in a command rule, a scalar `match.command`) are refused
//!   naming the line that replaces them, before the strict decode, whose
//!   unknown-key refusal could not say what to write instead.
//! - **Then** the strict decode into command-rules' document, and its
//!   validation.
//!
//! YAML that yaml.v3 reads and angzarr-yaml refuses, or reads otherwise,
//! is listed in the workspace's `fixtures/divergences.yaml` (ruling L5).

use std::path::{Path, PathBuf};

use angzarr_yaml::versioned::LoadError;
use command_rules::Config;
use file_system::Fs;

mod error;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{NoConfig, ReadError, EN_US};

/// The document kind refusals name.
pub const KIND: &str = "ltk config";

/// The config's generation.
pub const CURRENT: u32 = 1;

/// The names tried in each directory, in order (Go's configSearch): the
/// `.ltk/` layout first, then the flat and the legacy names.
pub const SEARCHED: [&str; 5] = [
    ".ltk/config.yaml",
    ".ltk.yaml",
    "llm-tool-killer.yaml",
    ".llm-tool-killer.yaml",
    ".config/llm-tool-killer.yaml",
];

/// The nearest config from `fs`'s working directory, or none.
pub fn discover(fs: &dyn Fs) -> Option<PathBuf> {
    let _ = fs;
    todo!("rules-config: the config found as Go finds it")
}

/// The config at `path`, read and validated.
pub fn read(fs: &dyn Fs, path: &Path) -> Result<Config, ReadError> {
    let _ = (fs, path);
    todo!("rules-config: the config read")
}

/// The config `text` (from `source`, a path, named in refusals) holds.
pub fn parse(source: Option<&str>, text: &str) -> Result<Config, LoadError> {
    let _ = (source, text);
    todo!("rules-config: the config parsed as Go parses it")
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
