//! What the tests build configs and command graphs with.

use command_graph::{Connector, Job, Pipeline, Redirect, Script, Shell, SimpleCommand};

use crate::document::Document;
use crate::{Config, ConfigError};

/// `yaml` decoded as the config reader decodes it, then validated.
pub(crate) fn config(yaml: &str) -> Result<Config, ConfigError> {
    let value = match angzarr_yaml::parse(yaml).expect("the test's YAML parses") {
        // An empty document is an empty mapping, as the versioned loader
        // makes it.
        angzarr_yaml::Value::Null => angzarr_yaml::Value::Map(Vec::new()),
        value => value,
    };
    let document: Document = angzarr_yaml::from_value(&value).expect("the test's YAML decodes");
    Config::from_document(document)
}

/// The config `yaml` writes, or why not: its YAML, its decode or its
/// validation.
pub(crate) fn read(yaml: &str) -> Result<Config, String> {
    let value = match angzarr_yaml::parse(yaml).map_err(|e| format!("{e:?}"))? {
        angzarr_yaml::Value::Null => angzarr_yaml::Value::Map(Vec::new()),
        value => value,
    };
    let document: Document = angzarr_yaml::from_value(&value).map_err(|e| format!("{e:?}"))?;
    Config::from_document(document).map_err(|e| format!("{e:?}"))
}

/// The config `yaml` writes, which must be valid (Go's mustParse).
pub(crate) fn valid(yaml: &str) -> Config {
    config(yaml).unwrap_or_else(|e| panic!("{e}\n{yaml}"))
}

/// One deny rule `r` matching `matching` (a flow mapping), explained
/// (Go's denyRule).
pub(crate) fn deny_rule(matching: &str) -> String {
    format!("rules:\n  - id: r\n    match: {matching}\n    message: m\n")
}

pub(crate) fn command(argv: &[&str]) -> SimpleCommand {
    SimpleCommand {
        argv: argv.iter().map(|w| w.to_string()).collect(),
        ..SimpleCommand::default()
    }
}

/// A one-command script in `shell` (Go's cmd).
pub(crate) fn one(shell: Shell, argv: &[&str]) -> Script {
    of(shell, vec![command(argv)])
}

/// A script of one pipeline in `shell`.
pub(crate) fn of(shell: Shell, commands: Vec<SimpleCommand>) -> Script {
    Script {
        shell,
        pipelines: vec![Pipeline {
            connector: Connector::First,
            commands,
        }],
    }
}

/// A script as fixtures/matcher.json writes it, the JSON Go's
/// encoding/json reads into an `ir.Script`.
pub(crate) fn script_of_json(value: &serde_json::Value) -> Script {
    let list = |key: &str| value[key].as_array().cloned().unwrap_or_default();
    Script {
        shell: value["shell"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .expect("a script's shell"),
        pipelines: list("pipelines")
            .iter()
            .map(|p| Pipeline {
                connector: match p["connector"].as_str().unwrap_or_default() {
                    "" => Connector::First,
                    ";" => Connector::Sequence,
                    "&&" => Connector::And,
                    "||" => Connector::Or,
                    other => panic!("connector {other:?}"),
                },
                commands: p["commands"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(command_of_json)
                    .collect(),
            })
            .collect(),
    }
}

fn command_of_json(value: &serde_json::Value) -> SimpleCommand {
    let list = |key: &str| value[key].as_array().cloned().unwrap_or_default();
    let text = |v: &serde_json::Value, key: &str| v[key].as_str().unwrap_or_default().to_string();
    SimpleCommand {
        assignments: list("assignments")
            .iter()
            .map(|a| command_graph::Assignment {
                name: text(a, "name"),
                value: text(a, "value"),
            })
            .collect(),
        argv: list("argv")
            .iter()
            .map(|w| w.as_str().expect("an argv word").to_string())
            .collect(),
        redirects: list("redirects")
            .iter()
            .map(|r| Redirect {
                op: text(r, "op"),
                target: text(r, "target"),
            })
            .collect(),
        nested: list("nested").iter().map(script_of_json).collect(),
        job: match value["background"].as_bool() {
            Some(true) => Job::Background,
            _ => Job::Foreground,
        },
    }
}
