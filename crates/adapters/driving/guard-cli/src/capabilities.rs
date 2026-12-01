//! `ltk capabilities`: what this binary can do, for a client to ask before it
//! relies on a command or a format. Built from one table ([`TABLE`]) that
//! each unit adds its rows to, so what is listed is what is wired: a test
//! holds every row to a command of the tree, and every command of the tree
//! to a row.

use std::io::Write;

use serde::Serialize;

use crate::companion::Format;
use crate::{CliError, Context, Wiring};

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
    pub shells: Vec<&'static str>,
    pub features: std::collections::BTreeMap<&'static str, bool>,
}

/// What this binary can do, as `context` and `wiring` say it.
pub(crate) fn capabilities(_context: &Context, _wiring: &Wiring<'_>) -> Capabilities {
    Capabilities {
        format: FORMAT,
        ltk_version: String::new(),
        config_schema_versions: Vec::new(),
        commands: TABLE.iter().map(|row| row.command.join(" ")).collect(),
        formats: FORMATS.to_vec(),
        engines: Vec::new(),
        shells: Vec::new(),
        features: TABLE
            .iter()
            .filter_map(|row| row.feature)
            .map(|name| (name, false))
            .collect(),
    }
}

/// Print it in `format`: JSON, or lines of text.
pub(crate) fn run(
    context: &Context,
    wiring: &Wiring<'_>,
    _format: Format,
    _out: &mut dyn Write,
) -> Result<(), CliError> {
    let _ = capabilities(context, wiring);
    todo!()
}

#[cfg(test)]
#[path = "capabilities.test.rs"]
mod tests;
