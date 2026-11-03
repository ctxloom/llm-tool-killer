//! The guard's command line. S0 holds the companion contract ctxloom reads
//! from ltk: `version` (`--format json` is ctxloom's boot probe; text is the
//! bare version) and `loadout --format yaml` (the document of the hooks,
//! the fragment and the command ltk contributes to a session, Go's with the
//! owner's reviewed corrections, `fixtures/reviewed.rs`). `check` and
//! `manage` come in their slices.
//!
//! The surface answers as Go ltk 0.7's does (the owner's ruling,
//! 2026-11-02), as `fixtures/go/surface.jsonl` records it: `version` in each
//! format Go's clifmt speaks, words after a command ignored, the last
//! `--format` winning, `--version` and `-v` printing cobra's line, and
//! every error `<program>: <catalog message>` on stderr in Go's words,
//! exit 1 (Go's exit ladder is 0 and 1 only, so clap's usage exit of 2 is
//! not used).
//!
//! A binary owns the parser: it flattens [`Globals`] and [`Command`] into
//! its own, beside whatever else it mounts (the hook's `evaluate`), and
//! [`parse`] answers help and usage errors.

mod companion;
mod error;

use std::ffi::OsString;
use std::io::{self, Write};

use angzarr_presentation::{Catalog, CatalogError, Source};
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Args, Parser, Subcommand};

pub use companion::{Format, LOADOUT};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{CliError, EN_US};

/// What the command line reads from its process besides its arguments.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Context {
    /// The program's name, as `version` reports it and every error's
    /// prefix: the binary's package name.
    pub program: &'static str,
    /// The binary's version, as `version` reports it.
    pub version: &'static str,
    /// The lock-taking protocol the binary's lock takers follow, as
    /// `version` reports it: ctxloom asks every running binary for it
    /// before it removes a lock file.
    pub lock_protocol: u32,
    /// Where stdout goes, which picks text over JSON.
    pub stdout: Stdout,
}

/// Where stdout goes: a terminal is answered in text, anything else in
/// JSON, unless `--format` says.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Stdout {
    Terminal,
    Redirected,
}

/// The catalog of every diagnostic the command line prints: its own and
/// presentation's, and `adapters'`, which only the composition root knows.
pub fn catalog(adapters: &[Source]) -> Result<Catalog, CatalogError> {
    let mut sources = vec![EN_US];
    sources.extend_from_slice(adapters);
    Catalog::en_us(&sources)
}

/// The global flags, every command's: a binary flattens them into its
/// parser.
#[derive(Args, Clone, PartialEq, Eq, Debug, Default)]
pub struct Globals {
    /// Output format: json, yaml, toml, text or markdown (the default:
    /// text on a terminal, else json); yaml alone for loadout.
    #[arg(long, global = true)]
    pub format: Option<String>,
}

/// The companion contract's commands. Words after a command are taken and
/// ignored, as Go's cobra commands take them.
#[derive(Subcommand, Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Print the ltk version.
    Version {
        #[arg(hide = true)]
        ignored: Vec<String>,
    },
    /// Print the context, commands and hooks ltk contributes to a session:
    /// the loadout document ctxloom reads (`ltk loadout --format yaml`).
    Loadout {
        #[arg(hide = true)]
        ignored: Vec<String>,
    },
}

/// The command line `args` (the program name first) parsed as `P`, or the
/// exit code of answering it without a command: help on `out` (also when
/// no command is given, as Go answers), cobra's version line for
/// `--version` or `-v`, a usage error on `err` in Go's words, exit 1.
pub fn parse<P: Parser>(
    args: impl IntoIterator<Item = OsString>,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<P, u8> {
    let command = P::command()
        .version(context.version)
        .disable_version_flag(true)
        .args_override_self(true)
        .arg(
            clap::Arg::new("version")
                .short('v')
                .long("version")
                .help("Print the ltk version")
                .action(clap::ArgAction::Version),
        );
    let parsed = command
        .clone()
        .try_get_matches_from(args)
        .and_then(|mut matches| P::from_arg_matches_mut(&mut matches));
    parsed.map_err(|e| match e.kind() {
        ErrorKind::DisplayVersion => {
            let _ = writeln!(out, "{} version {}", context.program, context.version);
            0
        }
        ErrorKind::DisplayHelp => {
            let _ = write!(out, "{}", e.render());
            0
        }
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand | ErrorKind::MissingSubcommand => {
            let _ = write!(out, "{}", command.clone().render_help());
            0
        }
        _ => finish(Err(usage(&e, context)), context, catalog, err),
    })
}

/// A usage error in Go's words where Go has its own, else clap's.
fn usage(e: &clap::Error, context: &Context) -> CliError {
    let said = |kind: ContextKind| match e.get(kind) {
        Some(ContextValue::String(value)) => Some(value.clone()),
        _ => None,
    };
    match (e.kind(), said(ContextKind::InvalidArg)) {
        (ErrorKind::UnknownArgument, Some(arg)) => unknown_flag(&arg),
        (ErrorKind::InvalidValue, Some(arg))
            if said(ContextKind::InvalidValue).as_deref() == Some("") =>
        {
            CliError::NeedsArgument {
                flag: arg.split(' ').next().unwrap_or_default().to_string(),
            }
        }
        _ => match (e.kind(), said(ContextKind::InvalidSubcommand)) {
            (ErrorKind::InvalidSubcommand, Some(command)) => CliError::UnknownCommand {
                command,
                program: context.program.to_string(),
            },
            _ => CliError::Usage {
                detail: e.render().to_string(),
            },
        },
    }
}

/// pflag's two words for a flag nobody takes: a long one by its name
/// (any `=value` dropped), a short one by its letter and its word.
fn unknown_flag(arg: &str) -> CliError {
    match arg.strip_prefix("--") {
        Some(long) => CliError::UnknownFlag {
            flag: format!("--{}", long.split('=').next().unwrap_or_default()),
        },
        None => CliError::UnknownShorthand {
            shorthand: arg.trim_start_matches('-').chars().take(1).collect(),
            arg: arg.to_string(),
        },
    }
}

/// Run `command` under the global flags, writing to `out` and `err` with
/// messages from `catalog`; the exit code.
pub fn run(
    command: Command,
    globals: Globals,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let asked = globals.format.as_deref();
    let result = match command {
        Command::Version { .. } => Format::chosen(asked, context.stdout)
            .and_then(|format| companion::version(context, format, out).map_err(output_failed)),
        Command::Loadout { .. } => companion::loadout(asked, out),
    };
    finish(result, context, catalog, err)
}

/// The exit code of `result`, its error said on `err` after the program's
/// name.
fn finish(
    result: Result<(), CliError>,
    context: &Context,
    catalog: &Catalog,
    err: &mut dyn Write,
) -> u8 {
    match result {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(err, "{}: {}", context.program, catalog.message(&error));
            1
        }
    }
}

pub(crate) fn output_failed(error: io::Error) -> CliError {
    CliError::Output {
        detail: error.to_string(),
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
