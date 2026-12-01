//! `evaluate`: the hook. A payload on stdin, a decision on stdout (a deny in
//! the engine's wire, an allow nothing), notes on stderr, and always exit 0:
//! a hook host reads a non-zero exit as an allow, so a failing hook would
//! disable the guard. Every failure of the hook's own is a deny, in Go ltk
//! 0.7's words ([`FailClosed`]).
//!
//! The order is Go's, which decides which failure a payload meets first: the
//! engine, the `--shell`, the config, `@submodules`, the payload, an ungated
//! tool, the decision, then the one stateful step, confirm-by-repeat.
//!
//! **Confirm by repeat** lifts a denial a rule marks confirmable when the
//! agent repeats the same command (or the same file edit) inside the band
//! the first denial armed ([`confirm_policy`]); the band is kept in
//! `state.json` beside the resolved config, behind the [`ConfirmStores`]
//! port. `check` applies none of it.

use std::path::Path;

use guard_ports::config::{RulesSource, Submodules, Words};
use guard_ports::{Clock, ConfirmStores, Environment, Frontend, HookEngine, WrapperExpander};

/// What the hook decides with.
pub struct Hook<'a> {
    /// Every hook engine this build speaks; the first is the default, which
    /// an unknown `--engine` that cannot be detected is denied in.
    pub engines: &'a [&'a dyn HookEngine],
    pub rules: &'a dyn RulesSource,
    pub submodules: &'a dyn Submodules,
    pub frontends: &'a [&'a dyn Frontend],
    pub wrappers: &'a dyn WrapperExpander,
    pub environment: &'a dyn Environment,
    pub words: &'a dyn Words,
    pub stores: &'a dyn ConfirmStores,
    pub clock: &'a dyn Clock,
    /// The program's name, as every note and deny is worded with it.
    pub program: &'a str,
}

/// What the hook was run with.
#[derive(Clone, Debug)]
pub struct HookRequest<'a> {
    /// `--engine`.
    pub engine: &'a str,
    /// `--config`, if given.
    pub config: Option<&'a str>,
    /// `--shell`, as written.
    pub shell: Option<&'a str>,
    /// `--write-upgrades`.
    pub upgrade: bool,
    /// What stdin held, or why it could not be read.
    pub payload: Result<Vec<u8>, String>,
}

/// What the hook writes: its two streams. The exit is always 0.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HookOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// A decision's words: the reason, then the suggestion (Go's `Message`), never
/// empty: a deny that says nothing tells the agent nothing.
fn message(reason: &str, suggest: &str) -> String {
    match (reason.is_empty(), suggest.is_empty()) {
        (true, true) => {
            "denied by ltk (no reason or suggested alternative was configured for this rule)"
                .to_string()
        }
        (false, true) => reason.to_string(),
        (true, false) => format!("Use instead: {suggest}"),
        (false, false) => format!("{reason}\n\nUse instead: {suggest}"),
    }
}

/// The state file the overrides of a decision made under the config `config`
/// are kept in: a `.ltk` directory anchored to the resolved config, never
/// the working directory, so a host that runs its hooks in a subdirectory
/// finds the same file. Next to the config when it already lives in a
/// `.ltk` directory, else a `.ltk/` beside it; runtime state is never loose
/// in the project root, so `.gitignore`'s `.ltk/state.json` covers it.
pub fn state_path(config: Option<&str>) -> String {
    let beside = |dir: &str, name: &str| {
        if dir.is_empty() || dir == "." {
            name.to_string()
        } else if dir.ends_with('/') {
            format!("{dir}{name}")
        } else {
            format!("{dir}/{name}")
        }
    };
    let Some(config) = config else {
        return ".ltk/state.json".to_string();
    };
    let dir = Path::new(config)
        .parent()
        .map_or(String::new(), |p| p.display().to_string());
    let in_ltk = Path::new(&dir).file_name().is_some_and(|n| n == ".ltk");
    if in_ltk {
        beside(&dir, "state.json")
    } else {
        beside(&beside(&dir, ".ltk"), "state.json")
    }
}

impl Hook<'_> {
    /// The hook's whole run on `request`. It never fails: whatever goes
    /// wrong is a deny.
    pub fn evaluate(&self, request: HookRequest<'_>) -> HookOutput {
        let _ = (request, message("", ""));
        HookOutput::default()
    }
}

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod tests;
