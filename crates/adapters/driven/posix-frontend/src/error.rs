//! Why a command line could not be lowered.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};
use command_graph::Shell;

/// A command line the frontend refuses: the caller's `on_parse_error`
/// decides what becomes of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ParseError {
    /// It does not parse in its dialect: the parser's own account.
    Syntax { shell: Shell, detail: String },
    /// Its brackets nest deeper than [`crate::NESTING_LIMIT`]: refused
    /// before parsing, so no depth of nesting can exhaust the stack
    /// (mitigation 2).
    TooDeep { shell: Shell, limit: usize },
    /// It holds more than [`crate::EXPANSION_LIMIT`] expansions (`$(`,
    /// `${`, `$[`), side by side or nested: the parser recurses on each
    /// one it finds inside another, so they are counted before it runs.
    TooManyExpansions { shell: Shell, limit: usize },
    /// The frontend faulted on it (a panic, caught): Go's "internal
    /// error" refusal, never a crash of the hook.
    Internal { shell: Shell, detail: String },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for ParseError {}

impl Diagnostic for ParseError {
    fn code(&self) -> &str {
        match self {
            ParseError::Syntax { .. } => code!("syntax"),
            ParseError::TooDeep { .. } => code!("too-deep"),
            ParseError::TooManyExpansions { .. } => code!("too-many-expansions"),
            ParseError::Internal { .. } => code!("internal"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            ParseError::Syntax { detail, .. } => vec![("ext_err_txt", Arg::Str(detail.clone()))],
            ParseError::TooDeep { shell, limit }
            | ParseError::TooManyExpansions { shell, limit } => vec![
                ("shell", Arg::Str(shell.name().to_string())),
                ("limit", Arg::Str(limit.to_string())),
            ],
            ParseError::Internal { shell, detail } => vec![
                ("shell", Arg::Str(shell.name().to_string())),
                ("ext_err_txt", Arg::Str(detail.clone())),
            ],
        }
    }
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![
        Box::new(ParseError::Syntax {
            shell: Shell::Bash,
            detail: "syntax error near `)`".to_string(),
        }),
        Box::new(ParseError::TooDeep {
            shell: Shell::Bash,
            limit: crate::NESTING_LIMIT,
        }),
        Box::new(ParseError::TooManyExpansions {
            shell: Shell::Bash,
            limit: crate::EXPANSION_LIMIT,
        }),
        Box::new(ParseError::Internal {
            shell: Shell::Bash,
            detail: "index out of bounds".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
