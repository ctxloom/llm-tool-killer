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

mod check;
mod cobra;
mod companion;
mod config;
mod error;
mod evaluate;
mod help;
mod schema;

use std::ffi::OsString;
use std::io::{self, Write};

use guard_ports::config::{ConfigSource, RulesSource, Submodules};
use guard_ports::{
    Clock, ConfirmStores, Environment, Frontend, HookEngine, NoWrappers, WrapperExpander,
};
use presentation::{Catalog, CatalogError, Source};

use cobra::{Flag, FlagKind, Kind, Reading, Spec, Usage};
pub use companion::{Format, LOADOUT};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{CliError, EN_US};
pub use evaluate::Input;
pub use schema::Schemas;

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
    /// Show the effective rules of the nearest config.
    ConfigShow {
        /// `--write-upgrades`.
        write_upgrades: bool,
    },
    /// List every problem the nearest config holds.
    ConfigValidate {
        /// `--write-upgrades`.
        write_upgrades: bool,
    },
    /// Whether a command (or a file edit) would be blocked.
    Check {
        /// `--command`, if given.
        command: Option<String>,
        /// `--path`, if given.
        path: Option<String>,
        /// `--config`: the file to read instead of searching for one.
        config: Option<String>,
        /// `--shell`: the dialect to parse the command as.
        shell: Option<String>,
        /// `--write-upgrades`.
        write_upgrades: bool,
    },
    /// Print the JSON Schema of a generation of the config: the one its
    /// `--schema-version` names (read at run), else the current one.
    ConfigSchema { schema_version: Option<String> },
    /// The hook: a payload on stdin, a decision on stdout.
    Evaluate {
        /// `--config`: the file to read instead of searching for one.
        config: Option<String>,
        /// `--shell`: force a dialect.
        shell: Option<String>,
        /// `--engine`: the hook engine's name.
        engine: String,
        /// `--write-upgrades`.
        write_upgrades: bool,
    },
}

/// What a command found runs: the tree's actions.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Action {
    Version,
    Loadout,
    ConfigShow,
    ConfigValidate,
    Check,
    ConfigSchema,
    Evaluate,
}

/// The switch of the commands that read a config: write an older
/// generation back as the current one, keeping a backup.
const WRITE_UPGRADES: &str = "write-upgrades";

/// The name of the root's `--format`, and of `loadout`'s own.
const FORMAT: &str = "format";

/// The root's `--format` usage: clifmt's FormatUsage.
const FORMAT_USAGE: &str = "Output format: json, yaml, toml, text, or markdown (default: text \
on a terminal, json when output is piped or redirected)";

/// The name of `config schema`'s flag.
const SCHEMA_VERSION: &str = "schema-version";

/// A command of `kind`, by its usage and short line, with no long text,
/// examples, flags or commands of its own yet.
fn command(usage: &str, short: String, kind: Kind<Action>) -> Spec<Action> {
    Spec {
        usage: usage.to_string(),
        short,
        long: String::new(),
        example: String::new(),
        kind,
        local: Vec::new(),
        persistent: Vec::new(),
        commands: Vec::new(),
    }
}

/// `check`: Go ltk's command, with `--path` and the answer's new fields.
fn check_command(program: &str) -> Spec<Action> {
    let text = |name, usage: &str| Flag {
        name,
        usage: usage.to_string(),
        kind: FlagKind::Text { default: "" },
    };
    Spec {
        long: format!(
            "Check evaluates a single shell command against the project's rules and reports
the verdict \u{2014} allow or deny, with the rule's message and suggested alternative as
separate fields.

Unlike `evaluate` (the hook path, which reads a hook payload on stdin and writes
the engine's wire format), check takes the command as a flag and emits a plain
{{decision, message, suggestion}} object \u{2014} for tools and humans asking \"would this
be blocked?\". It applies no confirm-by-repeat override: it reports what the rules
say, nothing stateful.

--path <file> asks the same of a file edit, against the path rules.

Structured formats (json) serialize the verdict, with the rule that decided it, the
shell it was parsed as, the config consulted and any warnings; text prints the human
verdict.

Unlike the hook, this is an explicit command, so it fails loud on a broken or
unreadable config rather than failing closed. {program} check answers a deny with exit 0."
        ),
        local: vec![
            text("command", "the shell command to check"),
            text(
                "path",
                "the file to check an edit of, against the path rules",
            ),
            text("config", "path to rules YAML (default: search cwd)"),
            text("shell", "force a shell dialect for parsing"),
                    Flag {
            name: WRITE_UPGRADES,
            usage: "write an older generation of the config back as the current one (the old file is kept as <file>.pre-<generation>)".to_string(),
            kind: FlagKind::Switch { shorthand: None },
        },
        ],
        ..command(
            "check",
            "Check whether a shell command would be allowed (structured output)".to_string(),
            Kind::Runs(Action::Check),
        )
    }
}

/// `evaluate`: the hook, Go ltk's command word for word.
fn evaluate_command() -> Spec<Action> {
    let text = |name, usage: &str, default| Flag {
        name,
        usage: usage.to_string(),
        kind: FlagKind::Text { default },
    };
    Spec {
        long: "Evaluate reads a hook payload (JSON) on stdin and emits an allow/deny decision.

It handles both kinds of payload the editing agent sends:

  \u{2022} a shell command (tool_input.command) \u{2014} parsed and matched against command
    rules, in the shell the tool implies (or --shell to force one).
  \u{2022} a file edit (tool_input.file_path) \u{2014} matched against file rules (path_rules):
    globs, directory subtrees (a trailing slash, e.g. vendor/), and the
    \"@submodules\" sentinel, which is resolved against this repo's .gitmodules so
    one rule blocks edits inside every submodule.

A denial is written in the engine's format (for Claude Code, a permissionDecision
on stdout, exit 0); an allow writes nothing. Intended to be run by the hook, not
by hand."
            .to_string(),
        local: vec![
            text("config", "path to rules YAML (default: search cwd)", ""),
            text("engine", "hook engine adapter", evaluate::DEFAULT_ENGINE),
            text(
                "shell",
                "force a shell dialect, overriding the engine's tool-derived shell",
                "",
            ),
            Flag {
                name: WRITE_UPGRADES,
                usage: "write an older generation of the config back as the current one (the old file is kept as <file>.pre-<generation>)".to_string(),
                kind: FlagKind::Switch { shorthand: None },
            },
        ],
        ..command(
            "evaluate",
            "Evaluate a hook payload from stdin and emit an allow/deny decision".to_string(),
            Kind::Runs(Action::Evaluate),
        )
    }
}

/// The `config` group: the extension's L1 and L2, which Go ltk does not have.
fn config_commands(program: &str) -> Spec<Action> {
    Spec {
        commands: vec![
            Spec {
                long: format!(
                    "show prints the effective rules of the nearest config (found as {program} \
finds it: the working directory, then each ancestor up to the repository's root): \
every default filled in, each rule with its index, its resolved mode and the lines it \
occupies in the file. With no config it says nothing is gated. A config that holds \
problems has no effective rules: `{program} config validate` lists them."
                ),
                example: format!("  {program} config show --format json"),
                local: vec![        Flag {
            name: WRITE_UPGRADES,
            usage: "write an older generation of the config back as the current one (the old file is kept as <file>.pre-<generation>)".to_string(),
            kind: FlagKind::Switch { shorthand: None },
        }],
                ..command(
                    "show",
                    "Show the effective rules of the nearest config".to_string(),
                    Kind::Runs(Action::ConfigShow),
                )
            },
            Spec {
                long: "validate lists every problem the nearest config holds, each with a stable code, the \
rule it is in, the line and column, and what to write instead. It exits 0 when the config is \
valid (or none is found) and 48 when it is not."
                    .to_string(),
                example: format!("  {program} config validate --format json"),
                local: vec![        Flag {
            name: WRITE_UPGRADES,
            usage: "write an older generation of the config back as the current one (the old file is kept as <file>.pre-<generation>)".to_string(),
            kind: FlagKind::Switch { shorthand: None },
        }],
                ..command(
                    "validate",
                    "List every problem the nearest config holds".to_string(),
                    Kind::Runs(Action::ConfigValidate),
                )
            },
            Spec {
                long: format!(
                    "schema prints the JSON Schema of a generation of {program}'s config, to check
.ltk/config.yaml as it is written. The current generation is printed unless
--schema-version names another; older generations are migrated when the config is
read, and their schemas accept the shapes that were removed."
                ),
                example: format!(
                    "  {program} config schema\n  {program} config schema --schema-version 1"
                ),
                local: vec![Flag {
                    name: SCHEMA_VERSION,
                    usage: "the generation to print (default: the current one)".to_string(),
                    kind: FlagKind::Text { default: "" },
                }],
                ..command(
                    "schema",
                    "Print the JSON Schema of a generation of the config".to_string(),
                    Kind::Runs(Action::ConfigSchema),
                )
            },
        ],
        ..command(
            "config",
            "Inspect the rules config".to_string(),
            Kind::Group,
        )
    }
}

/// The commands of `program`, Go ltk's texts with its name in them, added
/// in Go's order (cobra adds `help` last).
fn commands(program: &str) -> Spec<Action> {
    let version = command(
        "version",
        format!("Print the {program} version"),
        Kind::Runs(Action::Version),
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
        ..command(
            "loadout",
            format!(
                "Print the context, commands, hooks and MCP servers {program} contributes to a session"
            ),
            Kind::Runs(Action::Loadout),
        )
    };
    let config = config_commands(program);
    let check = check_command(program);
    let evaluate = evaluate_command();
    let help = Spec {
        long: format!(
            "Help provides help for any command in the application.\nSimply type {program} help \
             [path to command] for full details."
        ),
        ..command(
            "help [command]",
            "Help about any command".to_string(),
            Kind::Help,
        )
    };
    Spec {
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
        persistent: vec![Flag {
            name: FORMAT,
            usage: FORMAT_USAGE.to_string(),
            kind: FlagKind::Text { default: "" },
        }],
        commands: vec![version, loadout, config, check, evaluate, help],
        ..command(
            program,
            "Gate an LLM agent's shell commands and file edits via a pre-tool hook".to_string(),
            Kind::Group,
        )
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
        // Go's `cobra.NoArgs`: `evaluate` takes no operand, and says the
        // first it is given is no command of its own.
        Reading::Run {
            action: Action::Evaluate,
            values,
            operands,
        } if !operands.is_empty() => Err(report(
            &CliError::UnknownCommand {
                command: operands[0].clone(),
                program: format!("{} evaluate", context.program),
                suggestions: Vec::new(),
            },
            values.on_root(FORMAT),
            context,
            catalog,
            err,
        )),
        Reading::Run { action, values, .. } => Ok(Invocation {
            command: match action {
                Action::Version => Command::Version,
                Action::Loadout => Command::Loadout {
                    format: values.text(FORMAT).unwrap_or_default().to_string(),
                },
                Action::ConfigShow => Command::ConfigShow {
                    write_upgrades: values.on(WRITE_UPGRADES),
                },
                Action::ConfigValidate => Command::ConfigValidate {
                    write_upgrades: values.on(WRITE_UPGRADES),
                },
                Action::Check => Command::Check {
                    command: values.given("command").map(str::to_string),
                    path: values.given("path").map(str::to_string),
                    config: values.given("config").map(str::to_string),
                    shell: values.given("shell").map(str::to_string),
                    write_upgrades: values.on(WRITE_UPGRADES),
                },
                Action::Evaluate => Command::Evaluate {
                    config: values.given("config").map(str::to_string),
                    shell: values.given("shell").map(str::to_string),
                    engine: values
                        .text("engine")
                        .unwrap_or(evaluate::DEFAULT_ENGINE)
                        .to_string(),
                    write_upgrades: values.on(WRITE_UPGRADES),
                },
                Action::ConfigSchema => Command::ConfigSchema {
                    schema_version: values
                        .text(SCHEMA_VERSION)
                        .filter(|text| !text.is_empty())
                        .map(str::to_string),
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

/// Run `invocation` as if no config could be found, writing to `out` and
/// `err` with messages from `catalog`; the exit code. A binary that reads a
/// config runs it with [`run_with`].
pub fn run(
    invocation: Invocation,
    context: &Context,
    schemas: &dyn Schemas,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    run_with(
        invocation,
        context,
        catalog,
        &Wiring::reading(&config::NoConfig, schemas),
        out,
        err,
    )
}

/// What the commands that read the rules run on: the adapters the binary
/// composes.
pub struct Wiring<'a> {
    /// The config the `config` verbs inspect.
    pub config: &'a dyn ConfigSource,
    /// The config `check` decides against.
    pub rules: &'a dyn RulesSource,
    /// What `@submodules` stands for.
    pub submodules: &'a dyn Submodules,
    /// The frontends that parse the shells' command lines.
    pub frontends: &'a [&'a dyn Frontend],
    /// What expands a command's wrappers.
    pub wrappers: &'a dyn WrapperExpander,
    /// The environment the guarded command runs in.
    pub environment: &'a dyn Environment,
    /// The schemas `config schema` prints.
    pub schemas: &'a dyn Schemas,
    /// The hook engines `evaluate` speaks; the first is the default.
    pub engines: &'a [&'a dyn HookEngine],
    /// Where `evaluate` keeps the overrides it has armed.
    pub stores: &'a dyn ConfirmStores,
    /// The clock the overrides are judged on.
    pub clock: &'a dyn Clock,
    /// What `evaluate` reads its payload from.
    pub input: &'a dyn Input,
}

impl<'a> Wiring<'a> {
    /// A wiring that only inspects `config`: no config to decide against,
    /// no frontend, no wrapper, an empty environment.
    pub fn reading(config: &'a dyn ConfigSource, schemas: &'a dyn Schemas) -> Wiring<'a> {
        Wiring {
            schemas,
            config,
            rules: &config::NoConfig,
            submodules: &config::NoConfig,
            frontends: &[],
            wrappers: &NoWrappers,
            environment: &config::NoConfig,
            engines: &[],
            stores: &evaluate::Nothing,
            clock: &evaluate::Nothing,
            input: &evaluate::Nothing,
        }
    }
}

/// Run `invocation`, writing to `out` and `err` with messages from
/// `catalog`, the commands that read the rules running on `wiring`; the
/// exit code.
pub fn run_with(
    invocation: Invocation,
    context: &Context,
    catalog: &Catalog,
    wiring: &Wiring<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let Invocation { command, globals } = invocation;
    let asked = globals.format.as_deref();
    let result = match command {
        Command::ConfigShow { write_upgrades } | Command::ConfigValidate { write_upgrades } => {
            let verb = match command {
                Command::ConfigShow { .. } => config::Verb::Show,
                _ => config::Verb::Validate,
            };
            return config::run(
                (verb, write_upgrades),
                asked,
                context,
                catalog,
                wiring.config,
                out,
                err,
            );
        }
        Command::Check {
            command,
            path,
            config,
            shell,
            write_upgrades,
        } => {
            let request = check::Args {
                command,
                path,
                config,
                shell,
                write_upgrades,
            };
            return check::run(request, asked, context, catalog, wiring, out, err);
        }
        Command::Evaluate {
            config,
            shell,
            engine,
            write_upgrades,
        } => {
            let args = evaluate::Args {
                config,
                shell,
                engine,
                upgrade: write_upgrades,
            };
            return evaluate::run(args, context, catalog, wiring, out, err);
        }
        Command::Version => Format::chosen(asked, context.stdout)
            .and_then(|format| companion::version(context, format, out).map_err(output_failed)),
        Command::Loadout { format } => companion::loadout(&format, out),
        Command::ConfigSchema { schema_version } => {
            return config::schema(
                wiring.schemas,
                schema_version.as_deref(),
                asked,
                context,
                catalog,
                out,
                err,
            );
        }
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
#[path = "evaluate.test.rs"]
mod evaluate_tests;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
