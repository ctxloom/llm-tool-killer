//! A config's rules, validated: every field resolved to what it means
//! (the action's default, the alignment the action takes, a confirm rule's
//! window and delay), made from the document as Go's normalizeAndValidate
//! makes it, in Go's order, so the first refusal is Go's.

use command_graph::Shell;

use crate::document::Document;
use crate::{ConfigError, Pattern};

/// A config, validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub defaults: Defaults,
    pub rules: Vec<CommandRule>,
    pub path_rules: Vec<PathRule>,
}

/// What applies when no rule says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defaults {
    /// The dialect when nothing else names one; none: the resolver's
    /// own fallbacks.
    pub shell: Option<Shell>,
    /// What a command that does not parse is decided as (allow unless
    /// written).
    pub on_parse_error: Action,
    /// A confirm rule's window when it names none; 0 for none.
    pub repeat_window_seconds: i64,
    /// A confirm rule's delay when it names none; 0 for none.
    pub repeat_delay_seconds: i64,
}

/// What a rule (or the parse-error default) decides.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Allow,
    Deny,
}

impl Action {
    /// The action as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Action::Allow => "allow",
            Action::Deny => "deny",
        }
    }
}

/// How firmly a rule fires.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Fires, and its denial cannot be lifted (the default).
    Enable,
    /// Fires, and a repeat of the command inside the window lifts it.
    Confirm(Confirm),
    /// Kept in the file, never matches.
    Disable,
}

/// A confirm rule's window and delay, resolved against the defaults.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub window_seconds: i64,
    pub delay_seconds: i64,
}

/// What every rule carries, whatever it matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub action: Action,
    pub mode: Mode,
    pub message: String,
    pub suggest: String,
}

/// A command rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRule {
    pub rule: Rule,
    pub matching: CommandMatch,
}

/// The conditions a command must meet, all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandMatch {
    /// `[program, operand...]`.
    pub command: Vec<Pattern>,
    /// How the operand patterns line up, resolved: the written one, else
    /// the action's.
    pub align: Alignment,
    pub args_any: Vec<Pattern>,
    pub args_all: Vec<Pattern>,
    pub unless: Vec<Pattern>,
    pub backgrounded: Background,
    pub shells: Vec<Shell>,
}

/// How a command rule's operand patterns line up with the operands.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alignment {
    /// In order, not necessarily leading or contiguous: a deny's.
    Subsequence,
    /// Pattern i against operand i from the first: an allow's default.
    Prefix,
    /// The command is exactly the pattern: allow only.
    Exact,
}

impl Alignment {
    /// The alignment as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Alignment::Subsequence => "subsequence",
            Alignment::Prefix => "prefix",
            Alignment::Exact => "exact",
        }
    }
}

/// Whether a command rule asks the command to be detached from the
/// session (a trailing `&`, or nohup, setsid or disown).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Background {
    /// `backgrounded: true`.
    Required,
    /// No constraint: absent, or `false`.
    Either,
}

/// A file-edit rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRule {
    pub rule: Rule,
    /// Doublestar globs, a trailing `/` for a subtree, or
    /// [`crate::SUBMODULES`], as written.
    pub path: Vec<String>,
}

impl Config {
    /// The built-in config when none is found: no rules, and the defaults'
    /// own defaults (Go's `rules.Empty`).
    pub fn empty() -> Config {
        todo!("command-rules: the built-in allow-all config")
    }

    /// The config `document` writes, or the first refusal Go makes of it.
    pub fn from_document(document: Document) -> Result<Config, ConfigError> {
        let _ = document;
        todo!("command-rules: the document validated as Go validates it")
    }
}

#[cfg(test)]
#[path = "rules.test.rs"]
mod tests;
