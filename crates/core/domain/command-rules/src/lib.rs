//! The rule language: a config's rules ([`Config`]), made from the
//! document as written ([`document::Document`]) or refused with the rule,
//! field and reason Go ltk 0.7 refuses it with ([`ConfigError`]), and its
//! patterns ([`Pattern`]): RE2 expressions anchored to one argv element;
//! and what a config decides ([`Decision`]) of a command graph
//! ([`Config::evaluate`]) or a file edit ([`Config::evaluate_path`]), its
//! `@submodules` expanded first ([`Config::expand_submodules`]). Path
//! rules' globs are doublestar's, matched as doublestar v4 matches them.
//!
//! Parity with Go is the owner's ruling (2026-11-02, "parity with golang
//! version"): every config Go accepts reads here with the same meaning,
//! and every one it refuses is refused at the same place for the same
//! reason, but for what the workspace's `fixtures/divergences.yaml` lists.

mod collect;
pub mod document;
mod error;
mod evaluate;
mod glob;
mod matching;
mod pattern;
mod rules;
mod submodules;
#[cfg(test)]
mod testing;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{At, ConfigError, List, Problem, Removed, EN_US};
pub use evaluate::{Decision, Denial};
pub use glob::valid_glob;
pub use pattern::{Pattern, PatternError};
pub use rules::{
    Action, Alignment, Background, CommandMatch, CommandRule, Config, Confirm, Defaults, Mode,
    PathRule, Rule,
};
pub use submodules::SubmodulesError;

/// The longest a pattern's source may be, in bytes: rule patterns are
/// short argv shapes, and anything near this is a mistake.
pub const MAX_PATTERN_LEN: usize = 1024;

/// The longest confirm-by-repeat window a config may resolve to, per rule
/// or by default: refused above it, not clamped, so the author learns the
/// window was never honoured. It bounds the confirm store's accepted
/// read-modify-write race (ruling L8).
pub const MAX_CONFIRM_WINDOW_SECONDS: i64 = 30;

/// The path pattern a rule writes to mean every submodule's subtree: the
/// config reader leaves it as written, [`Config::expand_submodules`]
/// rewrites it, and left unexpanded it matches nothing.
pub const SUBMODULES: &str = "@submodules";
