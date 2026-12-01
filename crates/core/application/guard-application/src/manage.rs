//! `manage install` and `manage uninstall`: the hook put into, and taken out
//! of, an engine's settings, and the rules file a fresh install scaffolds.
//!
//! Each reports on the way through a notifier (what Go ltk says on stderr,
//! in its order), and a refusal ends it: what was said before it stays said.
//! `--print` is a dry run: it writes nothing, the scaffold included.

use std::path::{Path, PathBuf};

use file_system::Fs;
use guard_ports::{Engine, RuleCounter, Starters};

use crate::{ManageError, Notice};

/// Which settings file: the project's, or the user's.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    Project,
    Global,
}

/// Whether to write, or only show what would be written.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Write {
    Apply,
    Preview,
}

/// What a fresh rules file holds.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Starter {
    Defaults,
    Empty,
}

/// What to do with a rules file that is already there.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Existing {
    Keep,
    Replace,
}

/// What `manage install` and `manage uninstall` are asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    /// The engine by name, or none to detect it.
    pub engine: Option<String>,
    /// The settings file, or none for the engine's own.
    pub settings: Option<PathBuf>,
    /// The ltk invocation the hook runs.
    pub bin: String,
    /// The rules file the hook uses; empty for none.
    pub config: String,
    pub scope: Scope,
    pub write: Write,
    pub starter: Starter,
    pub existing: Existing,
}

/// What `manage` works through.
pub struct Services<'a> {
    pub fs: &'a dyn Fs,
    pub engines: &'a [&'a dyn Engine],
    pub rules: &'a dyn RuleCounter,
    pub starters: Starters<'a>,
    /// The user's home directory, if known.
    pub home: Option<&'a Path>,
}

/// A use case: [`install`] or [`uninstall`].
pub type Action =
    fn(&Services<'_>, &Request, &mut dyn FnMut(Notice)) -> Result<Option<Vec<u8>>, ManageError>;

/// Add the hook to the engine's settings, scaffolding the rules file first.
/// What it says on the way goes to `notify`; with [`Write::Preview`] the
/// settings that would be written are returned and nothing is.
///
/// # Errors
/// What stops it, after what it said before.
pub fn install(
    _services: &Services<'_>,
    _request: &Request,
    _notify: &mut dyn FnMut(Notice),
) -> Result<Option<Vec<u8>>, ManageError> {
    todo!()
}

/// Remove the hook from the engine's settings; nothing found rewrites
/// nothing. With [`Write::Preview`] the settings that would be written are
/// returned.
///
/// # Errors
/// As [`install`].
pub fn uninstall(
    _services: &Services<'_>,
    _request: &Request,
    _notify: &mut dyn FnMut(Notice),
) -> Result<Option<Vec<u8>>, ManageError> {
    todo!()
}

#[cfg(test)]
#[path = "manage.test.rs"]
mod tests;
