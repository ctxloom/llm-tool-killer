//! The guard's command line. S0 holds the companion contract ctxloom reads
//! from ltk: `version` (`--format json` is ctxloom's boot probe; text is the
//! bare version) and `loadout --format yaml` (the document of the hooks,
//! the fragment and the command ltk contributes to a session, Go's with the
//! owner's reviewed corrections, `fixtures/reviewed.rs`). `check` and
//! `manage` come in their slices.
//!
//! The surface answers as Go ltk 0.7's does (the owner's ruling,
//! 2026-11-02), as `fixtures/go/surface.jsonl` records it, apart from what
//! the workspace's `fixtures/divergences.yaml` lists:
//!
//! - the words are read as cobra and pflag read them ([`cobra`]), and help
//!   is laid out as cobra lays it out ([`help`]), over this binary's
//!   commands;
//! - `version` answers in each format Go's clifmt speaks;
//! - every error is `<program>: <catalog message>` on stderr in Go's
//!   words, exit 1 (Go's exit ladder is 0 and 1 only), or, when the
//!   root's `--format` was given before the error and names json, yaml or
//!   toml, clifmt's `{"error": ...}` envelope in that format, as cobrafmt's
//!   `Report` writes it.

// RED (S0 parity gaps): the reader and Go's text are stubs until the
// implementation commit, which constructs what they declare.
#[allow(dead_code)]
mod cobra;
mod companion;
mod error;
#[allow(dead_code)]
mod go_text;
mod help;

use std::ffi::OsString;
use std::io::{self, Write};

use angzarr_presentation::{Catalog, CatalogError, Source};

use cobra::{Flag, FlagKind, Kind, Reading, Spec, Usage};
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

/// A command line that reads: the command and the root's flags.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Invocation {
    pub command: Command,
    pub globals: Globals,
}

/// The root's flags, every command's that does not shadow them.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Globals {
    /// `--format`, if a word gave it: json, yaml, toml, text or markdown
    /// (the default: text on a terminal, else json).
    pub format: Option<String>,
}

/// The companion contract's commands. Words after a command that are no
/// flag's are taken and ignored, as Go's cobra commands take them.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Print the ltk version.
    Version,
    /// Print the loadout document ctxloom reads, in `format` (its own
    /// `--format`, which shadows the root's: yaml, the only one it
    /// prints, unless given).
    Loadout { format: String },
}

/// What a command found runs: the tree's actions.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Action {
    Version,
    Loadout,
}

/// The name of the root's `--format`, and of `loadout`'s own.
const FORMAT: &str = "format";

/// The root's `--format` usage: clifmt's FormatUsage.
const FORMAT_USAGE: &str = "Output format: json, yaml, toml, text, or markdown (default: text \
on a terminal, json when output is piped or redirected)";

/// The commands of `program`, Go ltk's texts with its name in them.
fn commands(program: &str) -> Spec<Action> {
    let runs = |usage: &str, short: String, action| Spec {
        usage: usage.to_string(),
        short,
        long: String::new(),
        example: String::new(),
        kind: Kind::Runs(action),
        local: Vec::new(),
        persistent: Vec::new(),
        commands: Vec::new(),
    };
    let version = runs(
        "version",
        format!("Print the {program} version"),
        Action::Version,
    );
    let loadout = Spec {
        long: format!(
            "loadout prints the ctxloom loadout {program} contributes \u{2014} a document with the RUN
bundle a session consumes and the typed INIT section setup consumes \u{2014} for
ctxloom to seed under the source ref ctxloom:companion@{program}, once the companion
is registered (ctxloom companion add).

ctxloom execs `{program} loadout --format yaml` and parses the document it
prints."
        ),
        example: format!("  {program} loadout"),
        local: vec![Flag {
            name: FORMAT,
            usage: "output format: yaml (the loadout document)".to_string(),
            kind: FlagKind::Text {
                default: companion::LOADOUT_FORMAT,
            },
        }],
        ..runs(
            "loadout",
            format!(
                "Print the context, commands, hooks and MCP servers {program} contributes to a session"
            ),
            Action::Loadout,
        )
    };
    let help = Spec {
        long: format!(
            "Help provides help for any command in the application.\nSimply type {program} help \
             [path to command] for full details."
        ),
        kind: Kind::Help,
        ..runs(
            "help [command]",
            "Help about any command".to_string(),
            Action::Version,
        )
    };
    Spec {
        usage: program.to_string(),
        short: "Gate an LLM agent's shell commands and file edits via a pre-tool hook".to_string(),
        long: format!(
            "{program} is a pre-tool hook for LLM coding agents. It gates two kinds of action:

  \u{2022} shell commands (Bash/PowerShell tools) \u{2014} matched by command rules
    (rules:), which parse the command and match each argument against an
    anchored regular expression, across shells.
  \u{2022} file edits (Edit/Write/MultiEdit/NotebookEdit tools) \u{2014} matched by file
    rules (path_rules:), which match the target file path against globs.

File rules use full globs (*, ?, [..], {{a,b}}, and ** which spans
directories). A trailing slash means a whole directory subtree (vendor/ blocks
everything under vendor). The special pattern \"@submodules\" expands to every
path in .gitmodules, so one rule blocks edits inside all git submodules.

On a denial the agent is handed your message and suggested alternative so it can
retry the right way. See https://ctxloom.dev/ltk/rules/ for the full rule model."
        ),
        example: String::new(),
        kind: Kind::Group,
        local: Vec::new(),
        persistent: vec![Flag {
            name: FORMAT,
            usage: FORMAT_USAGE.to_string(),
            kind: FlagKind::Text { default: "" },
        }],
        commands: vec![version, loadout, help],
    }
}

/// The command line `args` (the program name first) read as Go ltk reads
/// it, or the exit code of answering it without running a command: help
/// and the version line on `out`, an unknown help topic on `err` (exit 0,
/// as cobra), a usage error on `err` (exit 1).
pub fn parse(
    args: impl IntoIterator<Item = OsString>,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Invocation, u8> {
    let words: Vec<String> = args
        .into_iter()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let tree = commands(context.program);
    match cobra::read(&tree, &words) {
        Reading::Run { action, values, .. } => Ok(Invocation {
            command: match action {
                Action::Version => Command::Version,
                Action::Loadout => Command::Loadout {
                    format: values.text(FORMAT).unwrap_or_default().to_string(),
                },
            },
            globals: Globals {
                format: values.on_root(FORMAT).map(str::to_string),
            },
        }),
        Reading::Help(path) => {
            let _ = out.write_all(help::help(&path).as_bytes());
            Err(0)
        }
        Reading::UnknownTopic(words) => {
            let _ = err.write_all(help::unknown_topic(&tree, &words).as_bytes());
            Err(0)
        }
        Reading::Version => {
            let _ = writeln!(out, "{} version {}", context.program, context.version);
            Err(0)
        }
        Reading::Failed { error, values } => Err(report(
            &usage(error),
            values.on_root(FORMAT),
            context,
            catalog,
            err,
        )),
    }
}

/// A usage error, coded.
fn usage(error: Usage) -> CliError {
    match error {
        Usage::UnknownFlag { name } => CliError::UnknownFlag { name },
        Usage::UnknownShorthand { shorthand, cluster } => {
            CliError::UnknownShorthand { shorthand, cluster }
        }
        Usage::NeedsArgument { word } => CliError::NeedsArgument { word },
        Usage::BadSyntax { word } => CliError::BadFlagSyntax { word },
        Usage::NotABool { value, flag } => CliError::NotABool { value, flag },
        Usage::UnknownCommand {
            command,
            program,
            suggestions,
        } => CliError::UnknownCommand {
            command,
            program,
            suggestions,
        },
    }
}

/// Run `invocation`, writing to `out` and `err` with messages from
/// `catalog`; the exit code.
pub fn run(
    invocation: Invocation,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let Invocation { command, globals } = invocation;
    let asked = globals.format.as_deref();
    let result = match command {
        Command::Version => Format::chosen(asked, context.stdout)
            .and_then(|format| companion::version(context, format, out).map_err(output_failed)),
        Command::Loadout { format } => companion::loadout(&format, out),
    };
    match result {
        Ok(()) => 0,
        Err(error) => report(&error, asked, context, catalog, err),
    }
}

/// Say `error` on `err`, exit 1: in clifmt's envelope when the root's
/// `--format` was `asked` and names a structured format, else after the
/// program's name.
fn report(
    error: &CliError,
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    err: &mut dyn Write,
) -> u8 {
    let message = catalog.message(error);
    let envelope = asked
        .and_then(|asked| Format::chosen(Some(asked), context.stdout).ok())
        .and_then(|format| format.envelope(&message));
    let _ = match envelope {
        Some(envelope) => err.write_all(envelope.as_bytes()),
        None => writeln!(err, "{}: {message}", context.program),
    };
    1
}

pub(crate) fn output_failed(error: io::Error) -> CliError {
    CliError::Output {
        detail: error.to_string(),
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod parity;

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
