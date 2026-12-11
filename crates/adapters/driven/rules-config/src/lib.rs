//! The rules source: the config found ([`discover`]) and read ([`read`],
//! [`load`]) as Go ltk 0.7 finds and reads it, through tidemark's registry
//! of generations over the one YAML reader (serde-saphyr, YAML 1.2, strict
//! decode, no keep-unknown mode).
//!
//! - **Finding:** the working directory, then each ancestor, up to and
//!   including the first holding a `.git` *directory* (a `.git` file, a
//!   worktree's or a submodule's, is passed), each tried for
//!   [`SEARCHED`]'s names in order; the nearest wins. None found: the
//!   built-in allow-all config, which the edges disclose with [`NoConfig`].
//! - **Reading:** the kind [`KIND`], stamped `schema_version`, generations
//!   [`OLDEST`] to [`CURRENT`] ([`generations`]): an unstamped file (empty
//!   and comment-only ones included, and the extension's `version: N`) is
//!   generation 0, and every older generation is migrated to the current
//!   one in memory, never on disk, where Go refuses it (listed
//!   divergences). A stamp above [`CURRENT`] or not an integer is refused.
//! - **Writing:** only [`write_upgrades`] writes a config, replacing the
//!   file with its current generation after a backup: Go ltk refuses a
//!   file stamped with a generation it does not know, so no read may
//!   rewrite one.
//! - **Then** the strict decode into command-rules' document, and its
//!   validation. A current-generation file with a removed form is refused
//!   naming the line that replaces it, before the unknown-key refusal that
//!   could not say what to write instead.
//!
//! YAML that yaml.v3 reads and serde-saphyr refuses, or reads otherwise,
//! is listed in the workspace's `fixtures/divergences.yaml` (ruling L5).

use std::path::{Path, PathBuf};

use coded_diagnostic::Report;
use command_rules::document::Document;
use command_rules::{At, Config, ConfigError, List, Problem, Removed};
use file_system::Fs;
use tidemark::MigrateError;
use tidemark_files::{FilesError, Loader, Value, Written};
use tidemark_yaml::Yaml;

mod error;
mod generations;
mod inspect;
mod load;
mod marked;
mod schema;
mod source;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{NoConfig, ReadError, UnknownKey, EN_US};
pub use inspect::inspect;
pub use load::{LoadError, LoadProblem};
pub use schema::{schema, GENERATIONS};
pub use source::FsConfigSource;

/// The document kind refusals name.
pub const KIND: &str = "ltk config";

/// The key the generation is stamped under.
pub const STAMP: &str = "schema_version";

/// The oldest generation read.
pub const OLDEST: u32 = 0;

/// The config's generation.
pub const CURRENT: u32 = 2;

/// The reader's options, as the loader reads (tidemark-yaml's): YAML 1.2
/// booleans only, a duplicate key refused, a number with a leading zero a
/// string.
pub(crate) fn reader_options() -> serde_saphyr::Options {
    let mut options = serde_saphyr::Options::default();
    options.strict_booleans = true;
    options.duplicate_keys = serde_saphyr::DuplicateKeyPolicy::Error;
    options.leading_zero_numbers_as_strings = true;
    options
}

/// The names tried in each directory, in order (Go's configSearch): the
/// `.ltk/` layout first, then the flat name. The names Go also read
/// (`llm-tool-killer.yaml` and its dotted forms) are not (owner ruling Q11).
pub const SEARCHED: [&str; 2] = [".ltk/config.yaml", ".ltk.yaml"];

/// Whether `dir` is where a search for project files stops: it holds a
/// `.git` directory, or a `.git` file that makes it a linked worktree (its
/// `gitdir:` names a `worktrees/` directory of the repository). A
/// submodule's `.git` file points into `modules/` and is not a root: the
/// search goes on to the superproject, as it always has. The one rule the
/// config search and the lock search share.
pub fn is_repository_root(fs: &dyn Fs, dir: &Path) -> bool {
    let git = dir.join(".git");
    match fs.metadata(&git) {
        Ok(meta) if meta.kind == file_system::Kind::Dir => true,
        Ok(_) => fs
            .read_to_string(&git)
            .is_ok_and(|text| names_a_worktree(&text)),
        Err(_) => false,
    }
}

/// Whether a `.git` file's text points at a linked worktree's directory.
fn names_a_worktree(text: &str) -> bool {
    text.trim()
        .strip_prefix("gitdir:")
        .is_some_and(|target| target.trim().replace('\\', "/").contains("/worktrees/"))
}

/// The nearest config from `fs`'s working directory, or none. A working
/// directory that cannot be read is searched as `.`, as Go's is.
pub fn discover(fs: &dyn Fs) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = match fs.cwd() {
        Ok(cwd) => {
            let mut dirs = Vec::new();
            for dir in cwd.ancestors() {
                dirs.push(dir.to_path_buf());
                if is_repository_root(fs, dir) {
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

/// The config at `path`, read and validated; an older generation is
/// migrated in memory and the file left as it is.
pub fn read(fs: &dyn Fs, path: &Path) -> Result<Config, ReadError> {
    load(fs, path).map(|loaded| loaded.config)
}

/// A config read and migrated in memory: what it means, the generation it
/// was written as and the steps that carried it to the current one.
#[derive(Debug)]
pub struct Loaded {
    config: Config,
    file: tidemark_files::Loaded<Document>,
}

impl Loaded {
    /// What the config means.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// The generation the file was written as.
    pub fn from(&self) -> u32 {
        self.file.migrated.from
    }

    /// The generation each step that ran started from, in order: none when
    /// the file is current.
    pub fn applied(&self) -> &[u32] {
        &self.file.migrated.applied
    }
}

/// What [`write_upgrades`] did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Upgraded {
    /// The file was current: nothing was written.
    Current,
    /// The file was replaced by its current generation, its old bytes
    /// copied to `backup` first.
    Written { backup: PathBuf },
}

/// The config at `path`, read and migrated in memory; nothing is written.
pub fn load(fs: &dyn Fs, path: &Path) -> Result<Loaded, ReadError> {
    let shown = path.display().to_string();
    let refused = |problem| {
        ReadError::Refused(LoadError {
            kind: KIND.to_string(),
            source: Some(shown.clone()),
            problem,
        })
    };
    let file = tidemark_files::load(fs, path, &generations::layout(), &generations::registry())
        .map_err(|error| match error {
            FilesError::Read { path, ext_err_txt } => ReadError::Unreadable {
                path,
                detail: ext_err_txt,
            },
            other => refused(problem_of(fs, path, other)),
        })?;
    let config = Config::from_document(file.object().clone())
        .map_err(|e| refused(LoadProblem::Decode(Report::of(&e))))?;
    Ok(Loaded { config, file })
}

/// Write `loaded` back to its file as the current generation, a backup of
/// its bytes made first and never overwritten. The only writer of a config.
pub fn write_upgrades(fs: &dyn Fs, loaded: &Loaded) -> Result<Upgraded, ReadError> {
    let written = tidemark_files::write_back(
        fs,
        &generations::layout(),
        &generations::registry(),
        &loaded.file,
    )
    .map_err(|error| ReadError::UpgradeFailed {
        path: loaded.file.path().display().to_string(),
        cause: Report::of(&error),
    })?;
    Ok(match written {
        Written::Current => Upgraded::Current,
        Written::Replaced { backup, .. } => Upgraded::Written { backup },
    })
}

/// Why the file at `path` does not load, as the loader says it: its YAML,
/// its stamp, a step that cannot say a removed shape, or its decode.
fn problem_of(fs: &dyn Fs, path: &Path, error: FilesError) -> LoadProblem {
    match error {
        FilesError::Migrate { cause, .. } => migration_problem(cause),
        FilesError::Parse { ext_err_txt, .. } => {
            let tree = fs
                .read_to_string(path)
                .ok()
                .and_then(|text| Yaml::default().tree(&text).ok());
            match tree {
                None => LoadProblem::Yaml {
                    detail: ext_err_txt,
                },
                Some(tree) => LoadProblem::Decode(decode_report(&tree, &ext_err_txt)),
            }
        }
        other => LoadProblem::Decode(Report::of(&other)),
    }
}

/// A migration that did not run, as a load problem.
pub(crate) fn migration_problem(cause: MigrateError) -> LoadProblem {
    match cause {
        MigrateError::BadVersion { key, found } => LoadProblem::BadVersion { key, text: found },
        MigrateError::RootNotAMapping => LoadProblem::NotAMapping,
        MigrateError::TooNew { found, current } => LoadProblem::TooNew { found, current },
        MigrateError::TooOld { found, oldest } => LoadProblem::TooOld { found, oldest },
        // The step's own refusal is its diagnostic.
        MigrateError::StepFailed { cause, .. } => migration_problem(*cause),
        MigrateError::Caller(report) => LoadProblem::Decode(report),
        other => LoadProblem::Decode(Report::of(&other)),
    }
}

/// The refusal of a document that is YAML but does not decode: the first
/// removed form it holds, which names its replacement, else the decoder's
/// account.
fn decode_report(tree: &Value, detail: &str) -> Report {
    match removed_form(tree) {
        Some(removed) => Report::of(&removed),
        None => {
            Report::new(coded_diagnostic::code!("decode")).arg("ext_err_txt", detail.to_string())
        }
    }
}

/// The first removed form in the document's command rules (Go's
/// checkRemovedForms): the first rule holding one, its match's first key
/// that is one.
fn removed_form(root: &Value) -> Option<ConfigError> {
    let Some(Value::Seq(rules)) = root.entry(List::Rules.key()) else {
        return None;
    };
    rules.iter().enumerate().find_map(|(index, rule)| {
        let Some(Value::Map(matching)) = rule.entry("match") else {
            return None;
        };
        let removed = matching
            .iter()
            .find_map(|(key, value)| match (key.as_str(), value) {
                ("unless_arg_contains", _) => Some(Removed::UnlessArgContains),
                ("min_operands", _) => Some(Removed::MinOperands),
                ("path", _) => Some(Removed::MatchPath),
                ("command", Value::Seq(_) | Value::Map(_)) => None,
                ("command", _) => Some(Removed::ScalarCommand),
                _ => None,
            })?;
        let id = match rule.entry("id") {
            Some(Value::Str(id)) => id.clone(),
            _ => String::new(),
        };
        Some(ConfigError {
            at: At::Rule {
                list: List::Rules,
                index,
                id,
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
