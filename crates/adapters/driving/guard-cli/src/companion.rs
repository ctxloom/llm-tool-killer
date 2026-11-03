//! The companion contract ctxloom reads from ltk: `version --format json`,
//! which its boot probe parses (`name`, `version`, and `lock_protocol`,
//! which it asks of every running binary before it removes a lock file),
//! and `loadout --format yaml`, the document of the hooks and context ltk
//! contributes to a session. Both answer as Go ltk 0.7 does: `version` in
//! every format Go's clifmt speaks, `loadout` in yaml alone.

use std::io::{self, Write};
use std::str::FromStr;

use serde::Serialize;

use crate::{go_text, CliError, Context, Stdout};

/// The loadout document (`fixtures/go/loadout.yaml`) with the owner's
/// reviewed corrections (`fixtures/reviewed.rs`): a parity test holds it
/// to the fixture with those applied. Printed as it is, comments and all.
pub const LOADOUT: &str = include_str!("loadout.yaml");

/// The only format `loadout` prints in, and its `--format`'s default,
/// compared as given (Go's loadout refuses `YAML`).
pub(crate) const LOADOUT_FORMAT: &str = "yaml";

/// A format Go's clifmt speaks, as `version` answers in it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Format {
    Json,
    Yaml,
    Toml,
    Text,
    Markdown,
}

impl Format {
    /// The format `asked` names, else text on a terminal and JSON off one:
    /// clifmt's ResolveFormat, for which an explicit empty `--format` is
    /// text.
    pub fn chosen(asked: Option<&str>, stdout: Stdout) -> Result<Format, CliError> {
        match (asked, stdout) {
            (Some(""), _) => Ok(Format::Text),
            (Some(asked), _) => asked.parse(),
            (None, Stdout::Terminal) => Ok(Format::Text),
            (None, Stdout::Redirected) => Ok(Format::Json),
        }
    }

    /// clifmt's error envelope (`{"error": message}`) in this format, as
    /// cobrafmt's Report writes it on stderr; none for text and markdown,
    /// which say the error on one line instead.
    pub fn envelope(self, message: &str) -> Option<String> {
        match self {
            Format::Json => Some(format!(
                "{{\n  \"error\": {}\n}}\n",
                go_text::json_string(message)
            )),
            Format::Yaml => Some(format!("error: {}\n", go_text::yaml_message(message))),
            Format::Toml => Some(format!("error = {}\n", go_text::toml_string(message))),
            Format::Text | Format::Markdown => None,
        }
    }
}

impl FromStr for Format {
    type Err = CliError;

    /// A `--format` value as clifmt's ParseFormat reads it: any case,
    /// spaces around it ignored, `yml`, `txt` and `md` for yaml, text and
    /// markdown.
    fn from_str(value: &str) -> Result<Format, CliError> {
        match value.trim().to_lowercase().as_str() {
            "json" => Ok(Format::Json),
            "yaml" | "yml" => Ok(Format::Yaml),
            "toml" => Ok(Format::Toml),
            "text" | "txt" => Ok(Format::Text),
            "markdown" | "md" => Ok(Format::Markdown),
            _ => Err(CliError::UnsupportedFormat {
                value: value.to_string(),
            }),
        }
    }
}

/// What `version` reports, its fields in this order.
#[derive(Serialize)]
struct VersionJson<'a> {
    name: &'a str,
    version: &'a str,
    lock_protocol: u32,
}

/// `version` in `format`, as Go's clifmt writes it.
pub(crate) fn version(context: &Context, format: Format, out: &mut dyn Write) -> io::Result<()> {
    let Context {
        program: name,
        version,
        lock_protocol,
        ..
    } = *context;
    match format {
        Format::Json => angzarr_presentation::write_json(
            out,
            &VersionJson {
                name,
                version,
                lock_protocol,
            },
        ),
        Format::Yaml => {
            writeln!(
                out,
                "name: {name}\nversion: {version}\nlock_protocol: {lock_protocol}"
            )
        }
        // Go's TOML encoder sorts the keys.
        Format::Toml => writeln!(
            out,
            "lock_protocol = {lock_protocol}\nname = '{name}'\nversion = '{version}'"
        ),
        Format::Text => writeln!(out, "{version}"),
        Format::Markdown => writeln!(
            out,
            "**Name:** {name}\n**Version:** {version}\n**Lock Protocol:** {lock_protocol}"
        ),
    }
}

/// Print the loadout, unless `format` is other than yaml.
pub(crate) fn loadout(format: &str, out: &mut dyn Write) -> Result<(), CliError> {
    if format != LOADOUT_FORMAT {
        return Err(CliError::LoadoutFormat {
            format: format.to_string(),
        });
    }
    out.write_all(LOADOUT.as_bytes())
        .map_err(crate::output_failed)
}

#[cfg(test)]
#[path = "companion.test.rs"]
mod tests;
