//! Why a command did not complete.

use std::fmt;

use angzarr_diagnostic::{code, Arg, Diagnostic};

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
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        angzarr_diagnostic::display(self, f)
    }
}

impl Diagnostic for CliError {
    fn code(&self) -> &str {
        match self {
            CliError::Usage { .. } => code!("usage"),
            CliError::UnknownFlag { .. } => code!("unknown-flag"),
            CliError::UnknownShorthand { .. } => code!("unknown-shorthand"),
            CliError::UnknownCommand { .. } => code!("unknown-command"),
            CliError::NeedsArgument { .. } => code!("needs-argument"),
            CliError::UnsupportedFormat { .. } => code!("unsupported-format"),
            CliError::LoadoutFormat { .. } => code!("loadout-format"),
            CliError::Output { .. } => code!("output"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let text = |value: &String| Arg::Str(value.clone());
        match self {
            CliError::Usage { detail } | CliError::Output { detail } => {
                vec![("ext_err_txt", text(detail))]
            }
            CliError::UnknownFlag { flag } | CliError::NeedsArgument { flag } => {
                vec![("flag", text(flag))]
            }
            CliError::UnknownShorthand { shorthand, arg } => {
                vec![("shorthand", text(shorthand)), ("arg", text(arg))]
            }
            CliError::UnknownCommand { command, program } => {
                vec![("command", text(command)), ("program", text(program))]
            }
            CliError::UnsupportedFormat { value } => vec![("value", text(value))],
            CliError::LoadoutFormat { format } => vec![("format", text(format))],
        }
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
    let s = |value: &str| value.to_string();
    vec![
        Box::new(CliError::Usage {
            detail: s("error: unexpected argument 'x' found\n"),
        }),
        Box::new(CliError::UnknownFlag { flag: s("--json") }),
        Box::new(CliError::UnknownShorthand {
            shorthand: s("z"),
            arg: s("-z"),
        }),
        Box::new(CliError::UnknownCommand {
            command: s("bogus"),
            program: s("ltk"),
        }),
        Box::new(CliError::NeedsArgument {
            flag: s("--format"),
        }),
        Box::new(CliError::UnsupportedFormat { value: s("bogus") }),
        Box::new(CliError::LoadoutFormat { format: s("json") }),
        Box::new(CliError::Output {
            detail: s("broken pipe"),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
