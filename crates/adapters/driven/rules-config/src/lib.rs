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

use angzarr_diagnostic::Report;
use angzarr_yaml::versioned::{LoadError, Loader, Migrations};
use angzarr_yaml::Value;
use command_rules::document::Document;
use command_rules::{At, Config, ConfigError, List, Problem, Removed};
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

/// The nearest config from `fs`'s working directory, or none. A working
/// directory that cannot be read is searched as `.`, as Go's is.
pub fn discover(fs: &dyn Fs) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = match fs.cwd() {
        Ok(cwd) => {
            let mut dirs = Vec::new();
            for dir in cwd.ancestors() {
                dirs.push(dir.to_path_buf());
                let git = fs.metadata(&dir.join(".git"));
                if git.is_ok_and(|meta| meta.kind == file_system::Kind::Dir) {
                    break;
                }
            }
            dirs
        }
        Err(_) => vec![PathBuf::from(".")],
    };
    dirs.iter()
        .flat_map(|dir| SEARCHED.iter().map(move |name| dir.join(name)))
        .find(|candidate| fs.metadata(candidate).is_ok())
}

/// The config at `path`, read and validated.
pub fn read(fs: &dyn Fs, path: &Path) -> Result<Config, ReadError> {
    let shown = path.display().to_string();
    let text = fs.read_to_string(path).map_err(|e| ReadError::Unreadable {
        path: shown.clone(),
        detail: e.to_string(),
    })?;
    parse(Some(&shown), &text).map_err(ReadError::Refused)
}

/// The config `text` (from `source`, a path, named in refusals) holds.
pub fn parse(source: Option<&str>, text: &str) -> Result<Config, LoadError> {
    loader().load_as(source, text, |doc| {
        if let Some(removed) = removed_form(doc) {
            return Err(Report::of(&removed));
        }
        let document: Document = angzarr_yaml::from_value(doc).map_err(|e| Report::of(&e))?;
        Config::from_document(document).map_err(|e| Report::of(&e))
    })
}

/// The loader of the kind: stamped `schema_version`, at [`CURRENT`], with
/// no older generation to migrate.
fn loader() -> Loader {
    Migrations::new(KIND, CURRENT)
        .build()
        .expect("a kind with no steps is a whole chain")
}

/// The first removed form in the document's command rules (Go's
/// checkRemovedForms): the first rule holding one, its match's first key
/// that is one.
fn removed_form(doc: &Value) -> Option<ConfigError> {
    let rules = doc.get(List::Rules.key()).and_then(Value::as_seq)?;
    rules.iter().enumerate().find_map(|(index, rule)| {
        let matching = rule.get("match").and_then(Value::as_map)?;
        let removed = matching
            .iter()
            .find_map(|(key, value)| match (key.as_str(), value) {
                ("unless_arg_contains", _) => Some(Removed::UnlessArgContains),
                ("min_operands", _) => Some(Removed::MinOperands),
                ("path", _) => Some(Removed::MatchPath),
                ("command", Value::Scalar(_)) => Some(Removed::ScalarCommand),
                _ => None,
            })?;
        let id = rule.get("id").and_then(Value::as_str).unwrap_or_default();
        Some(ConfigError {
            at: At::Rule {
                list: List::Rules,
                index,
                id: id.to_string(),
                field: format!("match.{}", removed.key()),
            },
            problem: Problem::Removed(removed),
        })
    })
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
