//! Why a command did not complete.
//!
//! Each error Go ltk words its own way (cobra's, pflag's and clifmt's
//! words) is a variant of its own, so the catalog says it as Go does. An
//! error holds what it names as read; its args are those values as Go's
//! message writes them, `%q`-quoted where Go quotes them
//! (the go-text crate), since Go's quoting is not a catalog's to do.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

use go_text::{quote, quote_byte};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CliError {
    /// A flag the command does not take (`--json`): its name.
    UnknownFlag { name: String },
    /// A shorthand the command does not take: its byte, and the cluster
    /// from it on (`-zq` names `z` in `-zq`).
    UnknownShorthand { shorthand: u8, cluster: String },
    /// A command the program has none of, and the commands it may have
    /// meant (none, or cobra's suggestions).
    UnknownCommand {
        command: String,
        program: String,
        suggestions: Vec<String>,
    },
    /// A flag given no value (`--format` last): the word.
    NeedsArgument { word: String },
    /// A word pflag cannot read as a flag (`---x`, `--=x`).
    BadFlagSyntax { word: String },
    /// A switch given a value that is no bool: the value, and the flag as
    /// pflag names it (`-h, --help`).
    NotABool { value: String, flag: String },
    /// A `--format` naming no format Go's clifmt knows (json, yaml, toml,
    /// text, markdown).
    UnsupportedFormat { value: String },
    /// `loadout` asked for in a format other than yaml.
    LoadoutFormat { format: String },
    /// `config schema --schema-version` given a word that is no
    /// non-negative integer.
    SchemaVersionInvalid { text: String },
    /// `config schema` asked for a generation that has no schema: it, and
    /// the generations that do.
    NoSuchSchema {
        generation: u32,
        first: u32,
        last: u32,
    },
    /// `manage` was refused, in its own words.
    Manage(guard_application::ManageError),
    /// The answer could not be written out.
    Output { detail: String },
    /// A `--format` the config commands do not answer in (they speak text
    /// and json): the value as written.
    ConfigFormat { value: String },
    /// `check` with neither `--command` nor `--path`.
    CheckNeedsTarget,
    /// `evaluate --engine` names no hook host this binary answers: it, and
    /// those it does.
    UnknownHookEngine { engine: String, known: String },
    /// `check` with both.
    CheckTargets,
}

impl From<guard_application::ManageError> for CliError {
    fn from(error: guard_application::ManageError) -> CliError {
        CliError::Manage(error)
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for CliError {
    fn code(&self) -> &str {
        match self {
            CliError::UnknownFlag { .. } => code!("unknown-flag"),
            CliError::UnknownShorthand { .. } => code!("unknown-shorthand"),
            CliError::UnknownCommand { suggestions, .. } if suggestions.is_empty() => {
                code!("unknown-command")
            }
            CliError::UnknownCommand { .. } => code!("unknown-command-suggesting"),
            CliError::NeedsArgument { .. } => code!("needs-argument"),
            CliError::BadFlagSyntax { .. } => code!("bad-flag-syntax"),
            CliError::NotABool { .. } => code!("not-a-bool"),
            CliError::UnsupportedFormat { .. } => code!("unsupported-format"),
            CliError::LoadoutFormat { .. } => code!("loadout-format"),
            CliError::SchemaVersionInvalid { .. } => code!("schema-version-invalid"),
            CliError::NoSuchSchema { .. } => code!("no-such-schema"),
            CliError::Manage(error) => error.code(),
            CliError::Output { .. } => code!("output"),
            CliError::ConfigFormat { .. } => code!("config-format"),
            CliError::CheckNeedsTarget => code!("check-needs-target"),
            CliError::UnknownHookEngine { .. } => code!("unknown-hook-engine"),
            CliError::CheckTargets => code!("check-targets"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let text = |value: &str| Arg::Str(value.to_string());
        let quoted = |value: &str| Arg::Str(quote(value));
        match self {
            CliError::UnknownFlag { name } => vec![("flag", text(&format!("--{name}")))],
            CliError::UnknownShorthand { shorthand, cluster } => vec![
                ("shorthand", Arg::Str(quote_byte(*shorthand))),
                ("arg", text(&format!("-{cluster}"))),
            ],
            CliError::UnknownCommand {
                command,
                program,
                suggestions,
            } => {
                let mut args = vec![("command", quoted(command)), ("program", quoted(program))];
                if !suggestions.is_empty() {
                    let listed: String = suggestions.iter().map(|s| format!("\t{s}\n")).collect();
                    args.push(("suggestions", text(&listed)));
                }
                args
            }
            CliError::NeedsArgument { word } | CliError::BadFlagSyntax { word } => {
                vec![("word", text(word))]
            }
            CliError::NotABool { value, flag } => {
                vec![("value", quoted(value)), ("flag", quoted(flag))]
            }
            CliError::UnsupportedFormat { value } => vec![("value", quoted(value))],
            CliError::LoadoutFormat { format } => vec![("format", quoted(format))],
            CliError::SchemaVersionInvalid { text: given } => vec![("text", quoted(given))],
            CliError::NoSuchSchema {
                generation,
                first,
                last,
            } => vec![
                ("generation", Arg::from(*generation)),
                ("first", Arg::from(*first)),
                ("last", Arg::from(*last)),
            ],
            CliError::Manage(error) => error.args(),
            CliError::Output { detail } => vec![("ext_err_txt", text(detail))],
            CliError::ConfigFormat { value } => vec![("value", text(value))],
            CliError::CheckNeedsTarget | CliError::CheckTargets => Vec::new(),
            CliError::UnknownHookEngine { engine, known } => {
                vec![("engine", quoted(engine)), ("known", text(known))]
            }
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
        Box::new(CliError::UnknownFlag { name: s("json") }),
        Box::new(CliError::UnknownShorthand {
            shorthand: b'z',
            cluster: s("zq"),
        }),
        Box::new(CliError::UnknownCommand {
            command: s("bogus"),
            program: s("ltk"),
            suggestions: Vec::new(),
        }),
        Box::new(CliError::UnknownCommand {
            command: s("verson"),
            program: s("ltk"),
            suggestions: vec![s("version")],
        }),
        Box::new(CliError::NeedsArgument {
            word: s("--format"),
        }),
        Box::new(CliError::BadFlagSyntax { word: s("---x") }),
        Box::new(CliError::NotABool {
            value: s("x"),
            flag: s("-h, --help"),
        }),
        Box::new(CliError::UnsupportedFormat { value: s("bogus") }),
        Box::new(CliError::LoadoutFormat { format: s("json") }),
        Box::new(CliError::SchemaVersionInvalid { text: s("x") }),
        Box::new(CliError::NoSuchSchema {
            generation: 3,
            first: 0,
            last: 2,
        }),
        Box::new(CliError::Output {
            detail: s("broken pipe"),
        }),
        Box::new(CliError::ConfigFormat { value: s("yaml") }),
        Box::new(CliError::CheckNeedsTarget),
        Box::new(CliError::UnknownHookEngine {
            engine: s("claude-code"),
            known: s("opencode"),
        }),
        Box::new(CliError::CheckTargets),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
