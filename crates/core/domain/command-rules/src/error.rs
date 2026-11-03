//! Why a config is refused: where (the rule's list, index or id, and
//! field, or the default) and what (each of Go's validation sentinels, as
//! a code). The en-US messages are Go ltk 0.7's words, which the config
//! reader's parity tests hold them to; a value is written as Go writes it,
//! `%q`-quoted where Go quotes it.

use std::fmt;

use angzarr_diagnostic::{code, Arg, Diagnostic};
use go_text::quote;

/// A refused config: where, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ConfigError {
    pub at: At,
    pub problem: Problem,
}

/// Where a refusal is.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum At {
    /// A rule: its list and index, its id (empty when it has none), and
    /// the field (`match.command[2]`).
    Rule {
        list: List,
        index: usize,
        id: String,
        field: String,
    },
    /// A default: `defaults.<field>`.
    Defaults { field: &'static str },
}

/// The two rule lists.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum List {
    Rules,
    PathRules,
}

impl List {
    /// The list's key in the document.
    pub fn key(self) -> &'static str {
        match self {
            List::Rules => "rules",
            List::PathRules => "path_rules",
        }
    }
}

/// What is wrong: one of Go's sentinels (`internal/ltk/rules/errors.go`),
/// with what its message names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Problem {
    MissingId,
    DuplicateId,
    InvalidAction {
        value: String,
    },
    InvalidMode {
        value: String,
    },
    NoConditions,
    InvalidShell {
        value: String,
    },
    InvalidGlob {
        pattern: String,
    },
    EmptyPattern,
    /// A pattern longer than [`crate::MAX_PATTERN_LEN`] bytes.
    PatternTooLong,
    /// A pattern that does not compile: the pattern, and the regex
    /// engine's account of why (its own words, not Go's).
    InvalidPattern {
        pattern: String,
        detail: String,
    },
    OptionInCommand {
        pattern: String,
    },
    ArgsOnAllow,
    InvalidAlignment {
        value: String,
    },
    AlignmentForAction {
        align: String,
        action: String,
    },
    AlignmentNeedsCommand,
    DenyUnexplained,
    ConfirmNeedsWindow,
    /// A confirm window over [`crate::MAX_CONFIRM_WINDOW_SECONDS`].
    ConfirmWindowTooLong {
        window: i64,
    },
    DelayNotBelowWindow {
        delay: i64,
        window: i64,
    },
    /// A rule shape the language removed, with the line that replaces it.
    Removed(Removed),
    /// Seconds that are no decimal integer without a leading zero, as
    /// written: refused rather than read otherwise than Go's yaml.v3
    /// reads them (ruling L5; Go has no such refusal).
    NotAnInteger {
        text: String,
    },
}

/// The rule shapes the language removed, each refused with the line that
/// replaces it (Go's checkRemovedForms).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Removed {
    /// `match.unless_arg_contains`.
    UnlessArgContains,
    /// `match.min_operands`.
    MinOperands,
    /// `match.path` in a command rule.
    MatchPath,
    /// A scalar `match.command`.
    ScalarCommand,
}

impl Removed {
    /// The key under `match` it is found at.
    pub fn key(self) -> &'static str {
        match self {
            Removed::UnlessArgContains => "unless_arg_contains",
            Removed::MinOperands => "min_operands",
            Removed::MatchPath => "path",
            Removed::ScalarCommand => "command",
        }
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        angzarr_diagnostic::display(self, f)
    }
}

impl std::error::Error for ConfigError {}

impl Diagnostic for ConfigError {
    fn code(&self) -> &str {
        match &self.problem {
            Problem::MissingId => code!("missing-id"),
            Problem::DuplicateId => code!("duplicate-id"),
            Problem::InvalidAction { .. } => code!("invalid-action"),
            Problem::InvalidMode { .. } => code!("invalid-mode"),
            Problem::NoConditions => code!("no-conditions"),
            Problem::InvalidShell { .. } => code!("invalid-shell"),
            Problem::InvalidGlob { .. } => code!("invalid-glob"),
            Problem::EmptyPattern => code!("empty-pattern"),
            Problem::PatternTooLong => code!("pattern-too-long"),
            Problem::InvalidPattern { .. } => code!("invalid-pattern"),
            Problem::OptionInCommand { .. } => code!("option-in-command"),
            Problem::ArgsOnAllow => code!("args-on-allow"),
            Problem::InvalidAlignment { .. } => code!("invalid-alignment"),
            Problem::AlignmentForAction { .. } => code!("alignment-for-action"),
            Problem::AlignmentNeedsCommand => code!("alignment-needs-command"),
            Problem::DenyUnexplained => code!("deny-unexplained"),
            Problem::ConfirmNeedsWindow => code!("confirm-needs-window"),
            Problem::ConfirmWindowTooLong { .. } => code!("confirm-window-too-long"),
            Problem::DelayNotBelowWindow { .. } => code!("delay-not-below-window"),
            Problem::Removed(Removed::UnlessArgContains) => code!("removed-unless-arg-contains"),
            Problem::Removed(Removed::MinOperands) => code!("removed-min-operands"),
            Problem::Removed(Removed::MatchPath) => code!("removed-match-path"),
            Problem::Removed(Removed::ScalarCommand) => code!("removed-scalar-command"),
            Problem::NotAnInteger { .. } => code!("not-an-integer"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let quoted = |value: &str| Arg::Str(quote(value));
        let mut args = vec![("at", Arg::nested(&self.at))];
        match &self.problem {
            Problem::InvalidAction { value }
            | Problem::InvalidMode { value }
            | Problem::InvalidShell { value }
            | Problem::InvalidAlignment { value } => args.push(("value", quoted(value))),
            Problem::NotAnInteger { text } => args.push(("text", quoted(text))),
            Problem::InvalidGlob { pattern } | Problem::OptionInCommand { pattern } => {
                args.push(("pattern", quoted(pattern)));
            }
            Problem::PatternTooLong => {
                args.push(("max", Arg::Str(crate::MAX_PATTERN_LEN.to_string())));
            }
            Problem::InvalidPattern { pattern, detail } => {
                args.push(("pattern", quoted(pattern)));
                args.push(("ext_err_txt", Arg::Str(detail.clone())));
            }
            Problem::AlignmentForAction { align, action } => {
                args.push(("align", Arg::Str(align.clone())));
                args.push(("action", Arg::Str(action.clone())));
            }
            Problem::ConfirmWindowTooLong { window } => {
                args.push((
                    "max",
                    Arg::Str(crate::MAX_CONFIRM_WINDOW_SECONDS.to_string()),
                ));
                args.push(("window", Arg::Str(window.to_string())));
            }
            Problem::DelayNotBelowWindow { delay, window } => {
                args.push(("delay", Arg::Str(delay.to_string())));
                args.push(("window", Arg::Str(window.to_string())));
            }
            Problem::MissingId
            | Problem::DuplicateId
            | Problem::NoConditions
            | Problem::EmptyPattern
            | Problem::ArgsOnAllow
            | Problem::AlignmentNeedsCommand
            | Problem::DenyUnexplained
            | Problem::ConfirmNeedsWindow
            | Problem::Removed(_) => {}
        }
        args
    }
}

impl fmt::Display for At {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        angzarr_diagnostic::display(self, f)
    }
}

impl Diagnostic for At {
    fn code(&self) -> &str {
        match self {
            At::Rule { id, .. } if id.is_empty() => code!("at-index"),
            At::Rule { .. } => code!("at-rule"),
            At::Defaults { .. } => code!("at-defaults"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            At::Rule {
                list,
                index,
                id,
                field,
            } if id.is_empty() => vec![
                ("list", Arg::Str(list.key().to_string())),
                ("index", Arg::Str(index.to_string())),
                ("field", Arg::Str(field.clone())),
            ],
            At::Rule { id, field, .. } => vec![
                ("id", Arg::Str(quote(id))),
                ("field", Arg::Str(field.clone())),
            ],
            At::Defaults { field } => vec![("field", Arg::Str(field.to_string()))],
        }
    }
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines, for the catalog
/// tests.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let s = |v: &str| v.to_string();
    let at = At::Rule {
        list: List::Rules,
        index: 0,
        id: s("a"),
        field: s("match"),
    };
    let problems = vec![
        Problem::MissingId,
        Problem::DuplicateId,
        Problem::InvalidAction { value: s("block") },
        Problem::InvalidMode { value: s("off") },
        Problem::NoConditions,
        Problem::InvalidShell { value: s("fish") },
        Problem::InvalidGlob { pattern: s("[a") },
        Problem::EmptyPattern,
        Problem::PatternTooLong,
        Problem::InvalidPattern {
            pattern: s("("),
            detail: s("unclosed group"),
        },
        Problem::OptionInCommand { pattern: s("-f") },
        Problem::ArgsOnAllow,
        Problem::InvalidAlignment { value: s("loose") },
        Problem::AlignmentForAction {
            align: s("prefix"),
            action: s("deny"),
        },
        Problem::AlignmentNeedsCommand,
        Problem::DenyUnexplained,
        Problem::ConfirmNeedsWindow,
        Problem::ConfirmWindowTooLong { window: 31 },
        Problem::DelayNotBelowWindow {
            delay: 10,
            window: 10,
        },
        Problem::Removed(Removed::UnlessArgContains),
        Problem::Removed(Removed::MinOperands),
        Problem::Removed(Removed::MatchPath),
        Problem::Removed(Removed::ScalarCommand),
        Problem::NotAnInteger { text: s("010") },
    ];
    let mut samples: Vec<Box<dyn Diagnostic>> = problems
        .into_iter()
        .map(|problem| {
            Box::new(ConfigError {
                at: at.clone(),
                problem,
            }) as Box<dyn Diagnostic>
        })
        .collect();
    samples.push(Box::new(at));
    samples.push(Box::new(At::Rule {
        list: List::PathRules,
        index: 1,
        id: String::new(),
        field: s("id"),
    }));
    samples.push(Box::new(At::Defaults { field: "shell" }));
    samples.push(Box::new(crate::SubmodulesError {
        pattern: s("weird[/dir/"),
    }));
    samples
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
