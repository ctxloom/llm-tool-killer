//! The config document as written: what `.ltk/config.yaml` holds before
//! it is validated, every field as its text, decoded strictly (no key the
//! language does not have) by the config reader. [`crate::Config`] is
//! made from it, or a refusal naming the rule and field.
//!
//! The types serialize too (a field left out is left out), so a document
//! migrated from an older generation can be written back as it is.
//!
//! A field left out and a field left empty are the same, as Go's yaml.v3
//! decode makes them: its zero value.
//!
//! The seconds are kept as their text, and the rule language reads them
//! (decimal, no leading zero): yaml.v3 reads `010` as octal 8 and `0x1e`
//! as 30, so a reader taking `010` as 10 would misread Go's config
//! silently, where ruling L5 refuses what it cannot read as Go does.

use serde::{Deserialize, Serialize};

/// The whole document.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// The format generation, read by the versioned loader before the
    /// document is decoded: taken here so it is no unknown key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schema_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defaults: Option<DefaultsDocument>,
    /// Command rules, matched against every parsed shell command.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<CommandRuleDocument>>,
    /// File-edit rules, matched against the target of a file-editing tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_rules: Option<Vec<PathRuleDocument>>,
}

/// `defaults:`: what applies when no rule says.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefaultsDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_parse_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat_delay_seconds: Option<String>,
    /// Whether each denial is appended to the denial log.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_denials: Option<bool>,
}

/// One of `rules:`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CommandRuleDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_seconds: Option<String>,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub matching: Option<CommandMatchDocument>,
}

/// A command rule's `match:`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CommandMatchDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args_any: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args_all: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unless: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backgrounded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shells: Option<Vec<String>>,
}

/// One of `path_rules:`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PathRuleDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_seconds: Option<String>,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub matching: Option<PathMatchDocument>,
}

/// A path rule's `match:`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PathMatchDocument {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<Vec<String>>,
}
