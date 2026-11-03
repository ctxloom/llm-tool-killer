//! Why a command did not complete.

use std::fmt;

use angzarr_diagnostic::{Arg, Diagnostic};
use angzarr_presentation::UnknownFormat;

#[derive(Clone, PartialEq, Debug)]
pub enum CliError {
    /// The command line could not be parsed: clap's account of why, with
    /// the usage.
    Usage { detail: String },
    /// A format the command does not speak: yaml, which only `loadout`
    /// does.
    Format(UnknownFormat),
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

/// One value of every error this crate defines (not presentation's, which
/// it wraps), for the catalog tests.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    todo!("S0: one sample of each error")
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
