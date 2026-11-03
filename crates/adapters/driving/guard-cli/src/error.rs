//! Why a command did not complete.

use std::fmt;

use angzarr_diagnostic::{Arg, Diagnostic};

/// Each usage error Go ltk words its own way (cobra's and pflag's words)
/// is a variant of its own, so the catalog says it as Go does; any other
/// is clap's words, [`CliError::Usage`].
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CliError {
    /// The command line could not be parsed, for a reason Go words no way
    /// of its own: clap's account of why.
    Usage { detail: String },
    /// A flag no command takes (`--json`).
    UnknownFlag { flag: String },
    /// A one-letter flag no command takes: the letter, and the word it was
    /// in (`-z`).
    UnknownShorthand { shorthand: String, arg: String },
    /// A command the program has none of.
    UnknownCommand { command: String, program: String },
    /// A flag given no value (`--format` last).
    NeedsArgument { flag: String },
    /// A `--format` naming no format Go's clifmt knows (json, yaml, toml,
    /// text, markdown).
    UnsupportedFormat { value: String },
    /// `loadout` asked for in a format other than yaml.
    LoadoutFormat { format: String },
    /// The answer could not be written out.
    Output { detail: String },
}

impl fmt::Display for CliError {
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        todo!("S0: Display is the code and args")
    }
}

impl Diagnostic for CliError {
    fn code(&self) -> &str {
        todo!("S0: each error's code, by code!")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        todo!("S0: each error's args")
    }
}

/// This crate's en-US messages, its name first: what an edge's catalog
/// embeds to render its diagnostics.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every error this crate defines, for the catalog tests.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    todo!("S0: one sample of each error")
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
