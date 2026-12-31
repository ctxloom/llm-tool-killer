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

mod capabilities;
mod check;
mod cobra;
mod companion;
mod config;
mod error;
mod evaluate;
mod help;
mod locks;
mod log;
mod manage;
mod schema;

use std::ffi::OsString;
use std::io::{self, Write};

use guard_application::{Existing, Request, Scope, Starter, Write as WriteMode};
use guard_ports::config::{ConfigSource, RulesSource, Submodules};
use guard_ports::{
    Clock, ConfirmStores, DenialLog, Environment, EpochClock, Frontend, HookEngine, HookInput,
    LockBook, NoDenialLog, NoInput, NoLocks, NoWrappers, WrapperExpander,
};
use presentation::{Catalog, CatalogError, Source};

use cobra::{Flag, FlagKind, Kind, Reading, Spec, Usage};
pub use companion::{Format, LOADOUT};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{CliError, EN_US};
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
    let mut sources = vec![EN_US, guard_application::EN_US, guard_ports::EN_US];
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
        /// `--config`: the file to read instead of searching for one.
        config: Option<String>,
    },
    /// List every problem the nearest config holds.
    ConfigValidate {
        /// `--write-upgrades`.
        write_upgrades: bool,
        /// `--config`: the file to read instead of searching for one.
        config: Option<String>,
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
    ConfigSchema {
        schema_version: Option<String>,
        /// `--config`: print the schema of the generation this file is.
        config: Option<String>,
    },
    /// The denials the denial log holds.
    Log {
        /// `--since`: only denials at or after this time.
        since: Option<String>,
        /// `--config`: the config whose log it is, instead of the nearest.
        config: Option<String>,
    },
    /// Lock test files, or the test files of a commit.
    Lock {
        paths: Vec<String>,
        /// `--commit`.
        commit: Option<String>,
        /// `--config`.
        config: Option<String>,
    },
    /// Remove locks; the owner's verb, refused to an agent's shell.
    Unlock {
        paths: Vec<String>,
        /// `--config`.
        config: Option<String>,
    },
    /// Whether every locked file still holds what was locked.
    LocksCheck {
        /// `--config`.
        config: Option<String>,
    },
    /// Add the pre-tool hook to an engine's settings.
    Install(Request),
    /// Remove it.
    Uninstall(Request),
    /// What each engine's settings hold for ltk's hook, read-only.
    ManageStatus,
    /// What this binary can do.
    Capabilities,
    /// Decide the payload a hook host sends on stdin, and answer in the
    /// host's protocol.
    Evaluate {
        /// `--config`: the file to read instead of searching for one.
        config: Option<String>,
        /// `--shell`: the dialect to parse commands as.
        shell: Option<String>,
        /// `--engine`: the host whose protocol it is.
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
    Install,
    Uninstall,
    ManageStatus,
    Capabilities,
    Evaluate,
    Log,
    Lock,
    Unlock,
    LocksCheck,
}

/// The switch of the commands that read a config: write an older
/// generation back as the current one, keeping a backup.
const WRITE_UPGRADES: &str = "write-upgrades";

/// The flag that names the config file to read instead of searching for one.
const CONFIG: &str = "config";

/// The name of the root's `--format`, and of `loadout`'s own.
const FORMAT: &str = "format";

/// The root's `--format` usage: clifmt's FormatUsage.
const FORMAT_USAGE: &str = "Output format: json, yaml, toml, text, or markdown (default: text \
on a terminal, json when output is piped or redirected)";

/// The name of `config schema`'s flag.
const SCHEMA_VERSION: &str = "schema-version";

/// The program `manage` installs the hook for, and `--bin`'s default: Go's
/// progName.
const DEFAULT_BIN: &str = "ltk";

/// The rules file `manage` scaffolds and the hook uses, and `--config`'s
/// default.
const DEFAULT_CONFIG: &str = ".ltk/config.yaml";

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

/// `log`: the denials the denial log holds.
fn log_command(program: &str) -> Spec<Action> {
    let text = |name, usage: &str| Flag {
        name,
        usage: usage.to_string(),
        kind: FlagKind::Text { default: "" },
    };
    Spec {
        long: format!(
            "log prints the denials the denial log holds, oldest first: when each was, the rule \
that made it, whether it was of a command or of a file edit, the dialect the command was \
parsed as, and the command (masked, cut at 200 characters). The log is \
.ltk/denials.jsonl beside the state file, and {program} writes it only when the config says \
`defaults.log_denials: true`. A log with none is an empty list."
        ),
        local: vec![
            text(
                "since",
                "only the denials at or after this time (2026-12-01T10:00:00Z, or a date)",
            ),
            text(
                "config",
                "path to rules YAML whose log to read (default: search cwd)",
            ),
        ],
        ..command(
            "log",
            "Print the denials the denial log holds".to_string(),
            Kind::RunsWithoutArgs(Action::Log),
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
                name: CONFIG,
                usage: "path to rules YAML (default: search cwd)".to_string(),
                kind: FlagKind::Text { default: "" },
            }, Flag {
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
                name: CONFIG,
                usage: "path to rules YAML (default: search cwd)".to_string(),
                kind: FlagKind::Text { default: "" },
            }, Flag {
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
                local: vec![
                    Flag {
                name: CONFIG,
                usage: "path to rules YAML (default: search cwd)".to_string(),
                kind: FlagKind::Text { default: "" },
            },
                    Flag {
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

/// `manage install` or `manage uninstall`: no words but flags, and the
/// flags both take, in Go's words.
fn command_with_flags(usage: &str, short: &str, action: Action) -> Spec<Action> {
    let text = |name, usage: &str, default| Flag {
        name,
        usage: usage.to_string(),
        kind: FlagKind::Text { default },
    };
    let switch = |name, usage: &str| Flag {
        name,
        usage: usage.to_string(),
        kind: FlagKind::Switch { shorthand: None },
    };
    Spec {
        local: vec![
            text(
                "engine",
                "force an engine (default: auto-detect the most relevant)",
                "",
            ),
            text(
                "settings",
                "explicit settings file path (overrides the engine default)",
                "",
            ),
            text("bin", "the ltk invocation the hook should run", DEFAULT_BIN),
            text(
                "config",
                "rules file the hook should use (\"\" to omit)",
                DEFAULT_CONFIG,
            ),
            switch(
                "global",
                "target the user-level config instead of the project",
            ),
            switch(
                "print",
                "print the resulting config to stdout instead of writing",
            ),
            switch(
                "no-default-rules",
                "scaffold an empty rules file instead of the shipped defaults",
            ),
            switch(
                "force",
                "overwrite an existing rules file (a .bak backup is written first)",
            ),
        ],
        ..command(usage, short.to_string(), Kind::RunsWithoutArgs(action))
    }
}

/// The `manage` group: `install` and `uninstall`.
fn manage_commands() -> Spec<Action> {
    Spec {
        commands: vec![
            command_with_flags(
                "install",
                "Add the pre-tool hook to the most relevant LLM config",
                Action::Install,
            ),
            command_with_flags(
                "uninstall",
                "Remove the pre-tool hook from the LLM config",
                Action::Uninstall,
            ),
            Spec {
                long: "status reports, for each engine and for its project and its user settings, whether ltk's pre-tool hook is installed, the command it runs, whether its matcher is the one `manage install` writes now (an older one leaves tools ungated) and whether it is written the way `manage install` writes it. It reads, and writes nothing."
                    .to_string(),
                ..command(
                    "status",
                    "Report where the pre-tool hook is installed".to_string(),
                    Kind::RunsWithoutArgs(Action::ManageStatus),
                )
            },
        ],
        ..command(
            "manage",
            "Install or remove the pre-tool hook in your LLM agent's config".to_string(),
            Kind::Group,
        )
    }
}

/// `capabilities`: what this binary can do.
fn capabilities_command() -> Spec<Action> {
    Spec {
        long: "capabilities prints what this ltk can do, for a client to ask before it relies on a command or a format: its version, the generations of the config it reads and writes a schema for, its commands, the formats it answers in, the engines it installs into, the shells it parses and the features it has."
            .to_string(),
        ..command(
            "capabilities",
            "Print what this ltk can do".to_string(),
            Kind::RunsWithoutArgs(Action::Capabilities),
        )
    }
}

/// What the flags of `manage install` and `manage uninstall` ask.
fn manage_request(values: &cobra::Values) -> Request {
    let given = |name| values.text(name).filter(|text| !text.is_empty());
    fn flag<T>(values: &cobra::Values, name: &str, set: T, unset: T) -> T {
        if values.on(name) {
            set
        } else {
            unset
        }
    }
    Request {
        engine: given("engine").map(str::to_string),
        settings: given("settings").map(Into::into),
        bin: values.text("bin").unwrap_or(DEFAULT_BIN).to_string(),
        config: values.text("config").unwrap_or(DEFAULT_CONFIG).to_string(),
        scope: flag(values, "global", Scope::Global, Scope::Project),
        write: flag(values, "print", WriteMode::Preview, WriteMode::Apply),
        starter: flag(
            values,
            "no-default-rules",
            Starter::Empty,
            Starter::Defaults,
        ),
        existing: flag(values, "force", Existing::Replace, Existing::Keep),
    }
}

/// The command the action `action` of the line `values` reads.
fn command_read(action: Action, values: &cobra::Values, operands: &[String]) -> Command {
    match action {
        Action::Version => Command::Version,
        Action::Loadout => Command::Loadout {
            format: values.text(FORMAT).unwrap_or_default().to_string(),
        },
        Action::ConfigShow => Command::ConfigShow {
            config: values.given(CONFIG).map(str::to_string),
            write_upgrades: values.on(WRITE_UPGRADES),
        },
        Action::ConfigValidate => Command::ConfigValidate {
            config: values.given(CONFIG).map(str::to_string),
            write_upgrades: values.on(WRITE_UPGRADES),
        },
        Action::Check => Command::Check {
            command: values.given("command").map(str::to_string),
            path: values.given("path").map(str::to_string),
            config: values.given("config").map(str::to_string),
            shell: values.given("shell").map(str::to_string),
            write_upgrades: values.on(WRITE_UPGRADES),
        },
        Action::ManageStatus => Command::ManageStatus,
        Action::Capabilities => Command::Capabilities,
        Action::Log => Command::Log {
            since: values.given("since").map(str::to_string),
            config: values.given("config").map(str::to_string),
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
        Action::Lock => Command::Lock {
            paths: operands.to_vec(),
            commit: values.given("commit").map(str::to_string),
            config: values.given(CONFIG).map(str::to_string),
        },
        Action::Unlock => Command::Unlock {
            paths: operands.to_vec(),
            config: values.given(CONFIG).map(str::to_string),
        },
        Action::LocksCheck => Command::LocksCheck {
            config: values.given(CONFIG).map(str::to_string),
        },
        Action::Install => Command::Install(manage_request(values)),
        Action::Uninstall => Command::Uninstall(manage_request(values)),
        Action::ConfigSchema => Command::ConfigSchema {
            config: values.given(CONFIG).map(str::to_string),
            schema_version: values
                .text(SCHEMA_VERSION)
                .filter(|text| !text.is_empty())
                .map(str::to_string),
        },
    }
}

/// `loadout`, the companion contract's document.
fn loadout_command(program: &str) -> Spec<Action> {
    Spec {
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
    }
}

/// The test lock's verbs: `lock`, `unlock` and the `locks` group.
fn lock_commands(program: &str) -> Vec<Spec<Action>> {
    let config = || Flag {
        name: CONFIG,
        usage: "path to rules YAML (default: search cwd)".to_string(),
        kind: FlagKind::Text { default: "" },
    };
    let lock = Spec {
        long: format!(
            "lock records each named test file's path and content hash, and the commit it was \
approved at, in .ltk/locks.yaml; from then on {program} evaluate refuses an agent's edit of it. \
With --commit <rev> and no files, it locks the test files that commit added or changed and \
reports the rest. A test file is *.test.rs, anything under tests/, *.feature or a Gherkin step \
file; a production file that holds its tests inline is refused. Run it again after an approved \
edit to record the new content."
        ),
        example: format!("  {program} lock --commit HEAD
  {program} lock crates/x/tests/a.test.rs"),
        local: vec![
            Flag {
                name: "commit",
                usage: "the commit to record, and whose test files to lock when no file is named (default: HEAD)".to_string(),
                kind: FlagKind::Text { default: "" },
            },
            config(),
        ],
        ..command(
            "lock",
            "Lock reviewed test files against an agent's edits".to_string(),
            Kind::Runs(Action::Lock),
        )
    };
    let unlock = Spec {
        long: format!(
            "unlock removes the named files' locks. It is the owner's verb: {program}'s own \
rule refuses it to an agent's shell, so an agent asks the owner, who runs it in their own terminal."
        ),
        local: vec![config()],
        ..command(
            "unlock",
            "Remove test locks (the owner's verb)".to_string(),
            Kind::Runs(Action::Unlock),
        )
    };
    let locks = Spec {
        commands: vec![Spec {
            long: "check hashes every locked file and fails (exit 48) when one differs from what was locked or is gone: moved, renamed or deleted. It catches a shell write the hook cannot see; run it in the project's gate and in CI."
                .to_string(),
            local: vec![config()],
            ..command(
                "check",
                "Fail when a locked file no longer holds what was locked".to_string(),
                Kind::RunsWithoutArgs(Action::LocksCheck),
            )
        }],
        ..command("locks", "Inspect the test locks".to_string(), Kind::Group)
    };
    vec![lock, unlock, locks]
}

/// The commands of `program`, Go ltk's texts with its name in them, added
/// in Go's order (cobra adds `help` last).
fn commands(program: &str) -> Spec<Action> {
    let version = command(
        "version",
        format!("Print the {program} version"),
        Kind::Runs(Action::Version),
    );
    let loadout = loadout_command(program);
    let config = config_commands(program);
    let check = check_command(program);
    let manage = manage_commands();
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
        commands: vec![
            manage,
            capabilities_command(),
            evaluate_command(),
            version,
            loadout,
            config,
            check,
            log_command(program),
        ]
        .into_iter()
        .chain(lock_commands(program))
        .chain([help])
        .collect(),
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
        Reading::Run {
            action,
            values,
            operands,
        } => Ok(Invocation {
            command: command_read(*action, &values, &operands),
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

/// What the commands that read the rules run on: the adapters the binary
/// composes.
#[derive(Copy, Clone)]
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
    /// The services `manage` runs on.
    pub manage: &'a guard_application::Services<'a>,
    /// The hook engines `evaluate` speaks; the first is the default.
    pub engines: &'a [&'a dyn HookEngine],
    /// Where `evaluate` keeps the overrides it has armed.
    pub stores: &'a dyn ConfirmStores,
    /// Where the test locks are recorded.
    pub locks: &'a dyn LockBook,
    /// What `evaluate` reads the host's payload from.
    pub input: &'a dyn HookInput,
    /// Where a denial is logged, and read back from.
    pub denials: &'a dyn DenialLog,
    /// The time a denial is logged at and an override judged by.
    pub clock: &'a dyn Clock,
}

impl<'a> Wiring<'a> {
    /// A wiring that only inspects `config`: no config to decide against,
    /// no frontend, no wrapper, an empty environment.
    pub fn reading(
        config: &'a dyn ConfigSource,
        schemas: &'a dyn Schemas,
        manage: &'a guard_application::Services<'a>,
    ) -> Wiring<'a> {
        Wiring {
            schemas,
            manage,
            config,
            rules: &config::NoConfig,
            submodules: &config::NoConfig,
            frontends: &[],
            wrappers: &NoWrappers,
            environment: &config::NoConfig,
            engines: &[],
            stores: &evaluate::Nothing,
            locks: &NoLocks,
            input: &NoInput,
            denials: &NoDenialLog,
            clock: &EpochClock,
        }
    }
}

/// The verbs that decide or read back what decisions were made: `check`,
/// `evaluate` and `log`.
fn run_reading(
    command: Command,
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    wiring: &Wiring<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    match command {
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
            check::run(request, asked, context, catalog, wiring, out, err)
        }
        Command::Evaluate {
            config,
            shell,
            engine,
            write_upgrades,
        } => {
            let upgrade = write_upgrades;
            let args = evaluate::Args {
                config,
                shell,
                engine,
                upgrade,
            };
            evaluate::run(args, context, catalog, wiring, out, err)
        }
        Command::Log { since, config } => log::run(
            log::Args { since, config },
            asked,
            context,
            catalog,
            wiring,
            out,
            err,
        ),
        _ => unreachable!("only the verbs that decide are handed here"),
    }
}

/// Run `invocation`, writing to `out` and `err` with messages from
/// `catalog`, the commands that read the rules running on `wiring`; the
/// exit code.
pub fn run(
    invocation: Invocation,
    context: &Context,
    wiring: &Wiring<'_>,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let Invocation { command, globals } = invocation;
    let asked = globals.format.as_deref();
    let result = match command {
        Command::ConfigShow {
            write_upgrades,
            ref config,
        }
        | Command::ConfigValidate {
            write_upgrades,
            ref config,
        } => {
            let verb = match command {
                Command::ConfigShow { .. } => config::Verb::Show,
                _ => config::Verb::Validate,
            };
            return config::run(
                (verb, write_upgrades, config.as_deref()),
                asked,
                context,
                catalog,
                wiring.config,
                out,
                err,
            );
        }
        command @ (Command::Lock { .. } | Command::Unlock { .. } | Command::LocksCheck { .. }) => {
            let args = locks::Args::of(command);
            return locks::run(args, asked, context, catalog, wiring, out, err);
        }
        command @ (Command::Check { .. } | Command::Evaluate { .. } | Command::Log { .. }) => {
            return run_reading(command, asked, context, catalog, wiring, out, err);
        }
        Command::Version => Format::chosen(asked, context.stdout)
            .and_then(|format| companion::version(context, format, out).map_err(output_failed)),
        Command::Loadout { format } => companion::loadout(&format, out),
        Command::ConfigSchema {
            schema_version,
            config,
        } => {
            return config::schema(
                (wiring.schemas, wiring.config),
                (schema_version.as_deref(), config.as_deref()),
                asked,
                context,
                catalog,
                out,
                err,
            );
        }
        Command::Install(request) => manage_run(
            guard_application::install,
            &request,
            wiring,
            (context, catalog),
            out,
            err,
        ),
        Command::Uninstall(request) => manage_run(
            guard_application::uninstall,
            &request,
            wiring,
            (context, catalog),
            out,
            err,
        ),
        Command::ManageStatus => Format::chosen(asked, context.stdout)
            .and_then(|format| manage::status(wiring.manage, catalog, format, out)),
        Command::Capabilities => Format::chosen(asked, context.stdout)
            .and_then(|format| capabilities::run(context, wiring, format, out)),
    };
    match result {
        Ok(()) => 0,
        Err(error) => report(&error, asked, context, catalog, err),
    }
}

/// `manage install` or `manage uninstall` over the wiring's services.
fn manage_run(
    action: guard_application::Action,
    request: &Request,
    wiring: &Wiring<'_>,
    (context, catalog): (&Context, &Catalog),
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), CliError> {
    manage::run(action, request, wiring.manage, context, catalog, out, err)
}

/// Say `error` on `err`, in the family's conventions: the envelope when
/// the root's `--format` was `asked` and names json (json off a terminal
/// otherwise), else after the program's name; exit 48 (a refusal: a usage
/// error is one), or 32 when the answer could not be written.
fn report(
    error: &CliError,
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    err: &mut dyn Write,
) -> u8 {
    let tty = context.stdout == Stdout::Terminal;
    let format = config::chosen(asked, tty)
        .unwrap_or_else(|_| presentation::Format::choose(false, None, tty));
    let code = match error {
        CliError::Output { .. } | CliError::DecisionNotWritten { .. } => config::FAILED,
        _ => config::DECLINED,
    };
    config::refuse(error, code, format, context, catalog, err)
}

pub(crate) fn output_failed(error: io::Error) -> CliError {
    CliError::Output {
        detail: error.to_string(),
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod parity;

#[cfg(test)]
mod testing;

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod evaluate_tests;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
