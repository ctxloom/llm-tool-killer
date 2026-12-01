//! The rules source: the config found ([`discover`]) and read ([`read`],
//! [`parse`]) as Go ltk 0.7 finds and reads it, through the one reader,
//! serde-saphyr (YAML 1.2, strict decode, no keep-unknown mode).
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
//! YAML that yaml.v3 reads and serde-saphyr refuses, or reads otherwise,
//! is listed in the workspace's `fixtures/divergences.yaml` (ruling L5).

use std::path::{Path, PathBuf};

use coded_diagnostic::Report;
use command_rules::document::Document;
use command_rules::{At, Config, ConfigError, List, Problem, Removed};
use file_system::Fs;
use serde_json::Value;

mod error;
mod load;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{NoConfig, ReadError, EN_US};
pub use load::{LoadError, LoadProblem};

/// The document kind refusals name.
pub const KIND: &str = "ltk config";

/// The key the generation is stamped under.
pub const STAMP: &str = "schema_version";

/// The oldest generation read.
pub const OLDEST: u32 = 0;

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
    parse_text(Some(&shown), &text).map_err(ReadError::Refused)
}

/// A config read and migrated in memory: what it means, the generation it
/// was written as and the steps that carried it to the current one.
#[derive(Debug)]
pub struct Loaded {
    config: Config,
}

impl Loaded {
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn from(&self) -> u32 {
        todo!()
    }

    pub fn applied(&self) -> &[u32] {
        todo!()
    }
}

/// What [`write_upgrades`] did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Upgraded {
    /// The file was current: nothing was written.
    Current,
    /// The file was replaced by its current form, its old bytes copied to
    /// `backup` first.
    Written { backup: PathBuf },
}

/// The config at `path`, read and migrated in memory; nothing is written.
pub fn load(fs: &dyn Fs, path: &Path) -> Result<Loaded, ReadError> {
    read(fs, path).map(|config| Loaded { config })
}

/// Write `loaded` back to its file as the current generation, after a
/// backup. The only writer of a config.
pub fn write_upgrades(_fs: &dyn Fs, _loaded: &Loaded) -> Result<Upgraded, ReadError> {
    todo!()
}

/// The config `text` (from `source`, a path, named in refusals) holds.
fn parse_text(source: Option<&str>, text: &str) -> Result<Config, LoadError> {
    let fail = |problem| LoadError {
        kind: KIND.to_string(),
        source: source.map(str::to_string),
        problem,
    };
    // An empty or comment-only document is an empty mapping.
    let tree = match serde_saphyr::from_str::<Option<Value>>(text) {
        Ok(tree) => tree.unwrap_or_else(|| Value::Object(serde_json::Map::new())),
        Err(e) => {
            return Err(fail(LoadProblem::Yaml {
                detail: e.to_string(),
            }))
        }
    };
    let Value::Object(root) = &tree else {
        return Err(fail(LoadProblem::NotAMapping));
    };
    check_stamp(root).map_err(&fail)?;
    if let Some(removed) = removed_form(root) {
        return Err(fail(LoadProblem::Decode(Report::of(&removed))));
    }
    let document: Document = serde_saphyr::from_str::<Option<Document>>(text)
        .map_err(|e| {
            fail(LoadProblem::Decode(
                Report::new(coded_diagnostic::code!("decode")).arg("ext_err_txt", e.to_string()),
            ))
        })?
        .unwrap_or_default();
    Config::from_document(document).map_err(|e| fail(LoadProblem::Decode(Report::of(&e))))
}

/// The stamp, read to the config-versioning rule: absent is the current
/// generation (there is no older one to migrate from), a non-negative
/// integer is judged against [`CURRENT`], anything else is refused.
fn check_stamp(root: &serde_json::Map<String, Value>) -> Result<(), LoadProblem> {
    let Some(stamp) = root.get(STAMP) else {
        return Ok(());
    };
    let bad = |text: String| LoadProblem::BadVersion {
        key: STAMP.to_string(),
        text,
    };
    let found = match stamp {
        Value::Number(n) => n
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| bad(n.to_string()))?,
        Value::String(text) => text.parse::<u32>().map_err(|_| bad(text.clone()))?,
        Value::Null => return Err(bad(String::new())),
        other => return Err(bad(other.to_string())),
    };
    match found {
        0 => Err(LoadProblem::TooOld {
            found,
            oldest: CURRENT,
        }),
        n if n > CURRENT => Err(LoadProblem::TooNew {
            found,
            current: CURRENT,
        }),
        _ => Ok(()),
    }
}

/// The first removed form in the document's command rules (Go's
/// checkRemovedForms): the first rule holding one, its match's first key
/// that is one.
fn removed_form(root: &serde_json::Map<String, Value>) -> Option<ConfigError> {
    let rules = root.get(List::Rules.key()).and_then(Value::as_array)?;
    rules.iter().enumerate().find_map(|(index, rule)| {
        let matching = rule.get("match").and_then(Value::as_object)?;
        let removed = matching
            .iter()
            .find_map(|(key, value)| match (key.as_str(), value) {
                ("unless_arg_contains", _) => Some(Removed::UnlessArgContains),
                ("min_operands", _) => Some(Removed::MinOperands),
                ("path", _) => Some(Removed::MatchPath),
                ("command", Value::Array(_) | Value::Object(_)) => None,
                ("command", _) => Some(Removed::ScalarCommand),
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

#[cfg(test)]
#[path = "upgrade.test.rs"]
mod upgrade_tests;
