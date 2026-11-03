//! The config document as written: what `.ltk/config.yaml` holds before
//! it is validated, every field as its text, decoded strictly (no key the
//! language does not have) by the config reader. [`crate::Config`] is
//! made from it, or a refusal naming the rule and field.
//!
//! A field left out and a field left empty are the same, as Go's yaml.v3
//! decode makes them: its zero value.
//!
//! The seconds are kept as their text, and the rule language reads them
//! (decimal, no leading zero): yaml.v3 reads `010` as octal 8 and `0x1e`
//! as 30, so a reader taking `010` as 10 would misread Go's config
//! silently, where ruling L5 refuses what it cannot read as Go does.

use serde::Deserialize;

/// The whole document.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// The format generation, read by the versioned loader before the
    /// document is decoded: taken here so it is no unknown key.
    #[serde(default)]
    pub schema_version: Option<u32>,
    #[serde(default)]
    pub defaults: Option<DefaultsDocument>,
    /// Command rules, matched against every parsed shell command.
    #[serde(default)]
    pub rules: Option<Vec<CommandRuleDocument>>,
    /// File-edit rules, matched against the target of a file-editing tool.
    #[serde(default)]
    pub path_rules: Option<Vec<PathRuleDocument>>,
}

/// `defaults:`: what applies when no rule says.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefaultsDocument {
    #[serde(default)]
    pub shell: Option<String>,
    #[serde(default)]
    pub on_parse_error: Option<String>,
    #[serde(default)]
    pub repeat_window_seconds: Option<String>,
    #[serde(default)]
    pub repeat_delay_seconds: Option<String>,
}

/// One of `rules:`.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CommandRuleDocument {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub suggest: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub window_seconds: Option<String>,
    #[serde(default)]
    pub delay_seconds: Option<String>,
    #[serde(default, rename = "match")]
    pub matching: Option<CommandMatchDocument>,
}

/// A command rule's `match:`.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CommandMatchDocument {
    #[serde(default)]
    pub command: Option<Vec<String>>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub args_any: Option<Vec<String>>,
    #[serde(default)]
    pub args_all: Option<Vec<String>>,
    #[serde(default)]
    pub unless: Option<Vec<String>>,
    #[serde(default)]
    pub backgrounded: Option<bool>,
    #[serde(default)]
    pub shells: Option<Vec<String>>,
}

/// One of `path_rules:`.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PathRuleDocument {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub suggest: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub window_seconds: Option<String>,
    #[serde(default)]
    pub delay_seconds: Option<String>,
    #[serde(default, rename = "match")]
    pub matching: Option<PathMatchDocument>,
}

/// A path rule's `match:`.
#[derive(Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PathMatchDocument {
    #[serde(default)]
    pub path: Option<Vec<String>>,
}
