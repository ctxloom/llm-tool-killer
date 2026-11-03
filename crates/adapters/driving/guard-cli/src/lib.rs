//! The guard's command line. S0 holds the companion contract ctxloom reads
//! from ltk: `version` (`--format json` is ctxloom's boot probe; text is the
//! bare version) and `loadout --format yaml` (the document of the hooks,
//! the fragment and the command ltk contributes to a session, Go's with the
//! owner's reviewed corrections, `fixtures/reviewed.rs`). `check` and
//! `manage` come in their slices.
//!
//! A binary owns the parser: it flattens [`Globals`] and [`Command`] into
//! its own, beside whatever else it mounts (the hook's `evaluate`), and
//! [`parse`] answers help and usage errors. Text on a terminal, JSON off
//! one, unless `--format` says; stdout holds the answer alone. Exit 0, or 1
//! with the error on stderr: `<program>: <catalog message>` in text, its
//! envelope under an explicit `--format json` (Go's exit ladder is 0 and 1
//! only, so clap's usage exit of 2 is not used).

mod companion;
mod error;

use std::ffi::OsString;
use std::io::Write;

use angzarr_presentation::{Catalog, CatalogError, Source};
use clap::{Args, Parser, Subcommand};

pub use companion::Asked;
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{CliError, EN_US};

/// What the command line reads from its process besides its arguments.
#[derive(Clone, PartialEq, Eq, Debug)]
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
pub fn catalog(_adapters: &[Source]) -> Result<Catalog, CatalogError> {
    todo!("S0: the command line's catalog")
}

/// The global flags, every command's: a binary flattens them into its
/// parser.
#[derive(Args, Clone, PartialEq, Eq, Debug, Default)]
pub struct Globals {
    /// Output format: text, or json (the default when stdout is not a
    /// terminal); yaml, for loadout alone.
    #[arg(long, global = true)]
    pub format: Option<Asked>,
}

/// The companion contract's commands.
#[derive(Subcommand, Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Print the ltk version.
    Version,
    /// Print the context, commands and hooks ltk contributes to a session:
    /// the loadout document ctxloom reads (`ltk loadout --format yaml`).
    Loadout,
}

/// The command line `args` (the program name first) parsed as `P`, or the
/// exit code of answering it without a command: help on `out`, a usage
/// error on `err` as [`CliError::Usage`], exit 1.
pub fn parse<P: Parser>(
    _args: impl IntoIterator<Item = OsString>,
    _context: &Context,
    _catalog: &Catalog,
    _out: &mut dyn Write,
    _err: &mut dyn Write,
) -> Result<P, u8> {
    todo!("S0: parse, help and usage errors")
}

/// Run `command` under the global flags, writing to `out` and `err` with
/// messages from `catalog`; the exit code.
pub fn run(
    _command: Command,
    _globals: Globals,
    _context: &Context,
    _catalog: &Catalog,
    _out: &mut dyn Write,
    _err: &mut dyn Write,
) -> u8 {
    todo!("S0: version and loadout")
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
