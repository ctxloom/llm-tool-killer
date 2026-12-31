//! `ltk capabilities`: what this binary can do, for a client to ask before it
//! relies on a command or a format. Built from one table ([`TABLE`]) that
//! each unit adds its rows to, so what is listed is what is wired: a test
//! holds every row to a command of the tree, and every command of the tree
//! to a row.

use std::io::Write;

use serde::Serialize;

use crate::companion::Format;
use command_graph::Shell;

use crate::{output_failed, CliError, Context, Wiring};

/// The answer's format generation.
pub(crate) const FORMAT: u32 = 1;

/// One command, by the words that name it, and the feature that having it
/// means (none when it is no feature a client asks for).
pub(crate) struct Row {
    pub(crate) command: &'static [&'static str],
    pub(crate) feature: Option<&'static str>,
}

/// Every command this binary has, and the features they make. A unit that
/// adds a command adds its row here.
pub(crate) const TABLE: &[Row] = &[
    Row {
        command: &["version"],
        feature: None,
    },
    Row {
        command: &["loadout"],
        feature: Some("loadout_yaml"),
    },
    Row {
        command: &["config", "schema"],
        feature: Some("config_schema"),
    },
    Row {
        command: &["check"],
        feature: Some("check"),
    },
    Row {
        command: &["evaluate"],
        feature: Some("evaluate"),
    },
    Row {
        command: &["log"],
        feature: Some("denial_log"),
    },
    Row {
        command: &["config", "show"],
        feature: Some("config_show"),
    },
    Row {
        command: &["config", "validate"],
        feature: Some("config_validate"),
    },
    Row {
        command: &["manage", "install"],
        feature: Some("manage_install"),
    },
    Row {
        command: &["manage", "uninstall"],
        feature: Some("manage_uninstall"),
    },
    Row {
        command: &["manage", "status"],
        feature: Some("manage_status"),
    },
    Row {
        command: &["capabilities"],
        feature: Some("capabilities"),
    },
    Row {
        command: &["lock"],
        feature: Some("test_lock"),
    },
    Row {
        command: &["unlock"],
        feature: Some("test_unlock"),
    },
    Row {
        command: &["locks", "check"],
        feature: Some("locks_check"),
    },
];

/// The features that are a flag of a command or a field of its answer, each
/// with a command line that uses it (a test holds each to the tree).
pub(crate) const FLAG_FEATURES: &[(&str, &[&str])] = &[
    ("check_path", &["check", "--path", "x"]),
    (
        "check_shell",
        &["check", "--command", "x", "--shell", "bash"],
    ),
    ("config_flag", &["config", "validate", "--config", "x"]),
    (
        "write_upgrades",
        &["check", "--command", "x", "--write-upgrades"],
    ),
    // `evaluate` speaks Claude Code's wire (its default engine), and lifts a
    // denial a rule marks confirmable when the agent repeats the call.
    (
        "evaluate_claude_code",
        &["evaluate", "--engine", "claude-code"],
    ),
    ("confirm", &["evaluate"]),
];

/// The formats `--format` takes.
pub(crate) const FORMATS: [&str; 5] = ["json", "yaml", "toml", "text", "markdown"];

/// The answer.
#[derive(Serialize, Debug, PartialEq)]
pub(crate) struct Capabilities {
    pub format: u32,
    pub ltk_version: String,
    pub config_schema_versions: Vec<u32>,
    /// Each command by its words, `manage status`.
    pub commands: Vec<String>,
    pub formats: Vec<&'static str>,
    /// The hook hosts `manage` installs into.
    pub engines: Vec<String>,
    /// The hook hosts `evaluate --engine` answers.
    pub hook_engines: Vec<String>,
    pub shells: Vec<&'static str>,
    pub features: std::collections::BTreeMap<&'static str, bool>,
}

/// What this binary can do, as `context` and `wiring` say it.
pub(crate) fn capabilities(context: &Context, wiring: &Wiring<'_>) -> Capabilities {
    Capabilities {
        format: FORMAT,
        ltk_version: context.version.to_string(),
        config_schema_versions: wiring.schemas.generations().collect(),
        commands: TABLE.iter().map(|row| row.command.join(" ")).collect(),
        formats: FORMATS.to_vec(),
        engines: wiring
            .manage
            .engines
            .iter()
            .map(|engine| engine.name().to_string())
            .collect(),
        hook_engines: wiring
            .engines
            .iter()
            .map(|hook| hook.name().to_string())
            .collect(),
        shells: Shell::ALL.iter().map(|shell| shell.name()).collect(),
        features: TABLE
            .iter()
            .filter_map(|row| row.feature)
            .chain(FLAG_FEATURES.iter().map(|(name, _)| *name))
            .map(|name| (name, true))
            .collect(),
    }
}

/// Print it in `format`: JSON, or lines of text.
pub(crate) fn run(
    context: &Context,
    wiring: &Wiring<'_>,
    format: Format,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let answer = capabilities(context, wiring);
    match format {
        Format::Json => presentation::write_json(out, &answer),
        _ => out.write_all(text_of(context, &answer).as_bytes()),
    }
    .map_err(output_failed)
}

/// The answer as lines: the program and its version, then each list.
fn text_of(context: &Context, answer: &Capabilities) -> String {
    let versions: Vec<String> = answer
        .config_schema_versions
        .iter()
        .map(u32::to_string)
        .collect();
    let features: Vec<&str> = answer
        .features
        .iter()
        .filter(|(_, on)| **on)
        .map(|(name, _)| *name)
        .collect();
    format!(
        "{} {}\ncommands: {}\nformats: {}\nengines: {}\nhook engines: {}\nshells: {}\nconfig schema versions: {}\nfeatures: {}\n",
        context.program,
        answer.ltk_version,
        answer.commands.join(", "),
        answer.formats.join(", "),
        answer.engines.join(", "),
        answer.hook_engines.join(", "),
        answer.shells.join(", "),
        versions.join(", "),
        features.join(", ")
    )
}

#[cfg(test)]
#[path = "capabilities.test.rs"]
mod tests;
