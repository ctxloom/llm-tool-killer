//! The config's generations, each a type of its own, and the steps between
//! them (tidemark's registry).
//!
//! | Generation | What it is |
//! |---|---|
//! | 0 | No `schema_version` (the extension's `version: N` among them), read leniently |
//! | 1 | Go ltk 0.7's schema, stamped 1, read leniently: the removed shapes are accepted |
//! | 2 | [`Document`], Go 0.7's schema decoded strictly (current) |
//!
//! - **0 to 1** drops a top-level `version`.
//! - **1 to 2** writes each removed shape as the form Go's fix text names:
//!   a scalar `match.command` as its words, each escaped; a scalar
//!   `match.path` as a one-item list; `min_operands` as that many `.*`
//!   operand patterns after the command; `unless_arg_contains` as `unless`
//!   patterns; and a command rule whose match is a `path` alone as a path
//!   rule. What none of them can say (a `min_operands` beside `align:
//!   exact`, a `path` beside command keys) is refused with Go's removed-form
//!   diagnostic, naming the line that replaces it.
//!
//! Go ltk reads generation 1 only and refuses a file stamped 2, so nothing
//! writes a migration back unless asked ([`crate::write_upgrades`]).

use command_rules::document::{
    CommandMatchDocument, CommandRuleDocument, DefaultsDocument, Document, PathMatchDocument,
    PathRuleDocument,
};
use command_rules::{At, ConfigError, List, Problem, Removed};
use std::fmt;

use serde::de::{self, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use tidemark::{MigrateError, Registry, Unstamped};
use tidemark_files::Layout;
use tidemark_yaml::Yaml;

use crate::{CURRENT, OLDEST, STAMP};

/// A value written as one item or as a list of them.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub(crate) enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

/// Read as the reader reads every text field: a scalar is its text, a list
/// holds the text of each item (an untagged enum would read a number as no
/// string).
impl<'de> Deserialize<'de> for OneOrMany {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<OneOrMany, D::Error> {
        struct Reading;

        impl<'de> Visitor<'de> for Reading {
            type Value = OneOrMany;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a scalar or a list")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(text.to_string()))
            }

            fn visit_i64<E: de::Error>(self, n: i64) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(n.to_string()))
            }

            fn visit_u64<E: de::Error>(self, n: u64) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(n.to_string()))
            }

            fn visit_f64<E: de::Error>(self, n: f64) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(n.to_string()))
            }

            fn visit_bool<E: de::Error>(self, b: bool) -> Result<OneOrMany, E> {
                Ok(OneOrMany::One(b.to_string()))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<OneOrMany, A::Error> {
                let mut items = Vec::new();
                while let Some(item) = seq.next_element::<String>()? {
                    items.push(item);
                }
                Ok(OneOrMany::Many(items))
            }
        }

        deserializer.deserialize_any(Reading)
    }
}

impl OneOrMany {
    fn into_list(self) -> Vec<String> {
        match self {
            OneOrMany::One(item) => vec![item],
            OneOrMany::Many(items) => items,
        }
    }

    /// A scalar command is its words, each matched literally; a list is as
    /// written.
    fn into_command(self) -> Vec<String> {
        match self {
            OneOrMany::One(text) => text.split_whitespace().map(regex::escape).collect(),
            OneOrMany::Many(words) => words,
        }
    }
}

/// A command rule's `match:` with the shapes that were removed.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LooseCommandMatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    command: Option<OneOrMany>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    align: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    args_any: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    args_all: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unless: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    backgrounded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shells: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_operands: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unless_arg_contains: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<OneOrMany>,
}

/// One of `rules:`, its match loose.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LooseRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suggest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delay_seconds: Option<String>,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    matching: Option<LooseCommandMatch>,
}

/// A path rule's `match:` with a scalar `path`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LoosePathMatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path: Option<OneOrMany>,
}

/// One of `path_rules:`, its match loose.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LoosePathRule {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    suggest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    delay_seconds: Option<String>,
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    matching: Option<LoosePathMatch>,
}

/// `defaults:` as Go 0.7's schema has it: the current generation's, without
/// `log_denials`, which Go does not read.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct LooseDefaults {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shell: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on_parse_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repeat_window_seconds: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repeat_delay_seconds: Option<String>,
}

impl From<LooseDefaults> for DefaultsDocument {
    fn from(old: LooseDefaults) -> DefaultsDocument {
        DefaultsDocument {
            shell: old.shell,
            on_parse_error: old.on_parse_error,
            repeat_window_seconds: old.repeat_window_seconds,
            repeat_delay_seconds: old.repeat_delay_seconds,
            log_denials: None,
        }
    }
}

/// Generation 1: Go 0.7's schema, read leniently.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gen1 {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    defaults: Option<LooseDefaults>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<Vec<LooseRule>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path_rules: Option<Vec<LoosePathRule>>,
}

/// Generation 0: a document with no stamp, or one that says `version: N`.
#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Gen0 {
    /// The extension's key, whatever it held: dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    schema_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    defaults: Option<LooseDefaults>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rules: Option<Vec<LooseRule>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    path_rules: Option<Vec<LoosePathRule>>,
}

impl From<Gen0> for Gen1 {
    fn from(old: Gen0) -> Gen1 {
        Gen1 {
            schema_version: Some(1),
            defaults: old.defaults,
            rules: old.rules,
            path_rules: old.path_rules,
        }
    }
}

/// A removed shape the 1 to 2 step cannot say as a current one.
fn unsayable(index: usize, rule: &LooseRule, removed: Removed) -> MigrateError {
    MigrateError::caller(&ConfigError {
        at: At::Rule {
            list: List::Rules,
            index,
            id: rule.id.clone().unwrap_or_default(),
            field: format!("match.{}", removed.key()),
        },
        problem: Problem::Removed(removed),
    })
}

/// What a command rule becomes: itself, or a path rule.
enum Stepped {
    Command(CommandRuleDocument),
    Path(PathRuleDocument),
}

/// The rule at `index` in its current form.
fn step_rule(index: usize, rule: LooseRule) -> Result<Stepped, MigrateError> {
    let Some(matching) = rule.matching.clone() else {
        return Ok(Stepped::Command(command_rule(rule, None)));
    };
    if let Some(path) = matching.path.clone() {
        let alone = LooseCommandMatch {
            path: None,
            ..matching
        } == LooseCommandMatch::default();
        if !alone {
            return Err(unsayable(index, &rule, Removed::MatchPath));
        }
        return Ok(Stepped::Path(PathRuleDocument {
            id: rule.id,
            action: rule.action,
            message: rule.message,
            suggest: rule.suggest,
            mode: rule.mode,
            window_seconds: rule.window_seconds,
            delay_seconds: rule.delay_seconds,
            matching: Some(PathMatchDocument {
                path: Some(path.into_list()),
            }),
        }));
    }
    let stepped = step_match(index, &rule, matching)?;
    Ok(Stepped::Command(command_rule(rule, Some(stepped))))
}

fn command_rule(rule: LooseRule, matching: Option<CommandMatchDocument>) -> CommandRuleDocument {
    CommandRuleDocument {
        id: rule.id,
        action: rule.action,
        message: rule.message,
        suggest: rule.suggest,
        mode: rule.mode,
        window_seconds: rule.window_seconds,
        delay_seconds: rule.delay_seconds,
        matching,
    }
}

/// A command rule's match without its removed shapes.
fn step_match(
    index: usize,
    rule: &LooseRule,
    old: LooseCommandMatch,
) -> Result<CommandMatchDocument, MigrateError> {
    let mut command = old.command.map(OneOrMany::into_command);
    let operands = old.min_operands.unwrap_or(0) as usize;
    if operands > 0 {
        // "At least" cannot be said by an exact alignment.
        if old.align.as_deref() == Some("exact") {
            return Err(unsayable(index, rule, Removed::MinOperands));
        }
        let words = command.get_or_insert_with(Vec::new);
        if words.is_empty() {
            words.push(".*".to_string());
        }
        words.extend(std::iter::repeat_n(".*".to_string(), operands));
    }
    let mut unless = old.unless;
    if let Some(contains) = old.unless_arg_contains {
        unless.get_or_insert_with(Vec::new).extend(
            contains
                .iter()
                .map(|text| format!(".*{}.*", regex::escape(text))),
        );
    }
    Ok(CommandMatchDocument {
        command,
        align: old.align,
        args_any: old.args_any,
        args_all: old.args_all,
        unless,
        backgrounded: old.backgrounded,
        shells: old.shells,
    })
}

impl TryFrom<Gen1> for Document {
    type Error = MigrateError;

    fn try_from(old: Gen1) -> Result<Document, MigrateError> {
        let mut rules = Vec::new();
        let mut path_rules: Vec<PathRuleDocument> = old
            .path_rules
            .iter()
            .flatten()
            .cloned()
            .map(path_rule)
            .collect();
        let had_path_rules = old.path_rules.is_some();
        let had_rules = old.rules.is_some();
        let mut moved = false;
        for (index, rule) in old.rules.into_iter().flatten().enumerate() {
            match step_rule(index, rule)? {
                Stepped::Command(rule) => rules.push(rule),
                Stepped::Path(rule) => {
                    moved = true;
                    path_rules.push(rule);
                }
            }
        }
        Ok(Document {
            schema_version: Some(CURRENT),
            defaults: old.defaults.map(Into::into),
            rules: had_rules.then_some(rules),
            path_rules: (had_path_rules || moved).then_some(path_rules),
        })
    }
}

fn path_rule(rule: LoosePathRule) -> PathRuleDocument {
    PathRuleDocument {
        id: rule.id,
        action: rule.action,
        message: rule.message,
        suggest: rule.suggest,
        mode: rule.mode,
        window_seconds: rule.window_seconds,
        delay_seconds: rule.delay_seconds,
        matching: rule.matching.map(|m| PathMatchDocument {
            path: m.path.map(OneOrMany::into_list),
        }),
    }
}

/// The steps from generation [`OLDEST`] to [`CURRENT`].
pub(crate) fn registry() -> Registry<Document> {
    Registry::<Document>::builder(OLDEST, CURRENT)
        .forward::<Gen0, Gen1>(0)
        .forward::<Gen1, Document>(1)
        .build()
        .expect("the steps form one chain from the oldest generation to the current")
}

/// How a config file is read: YAML, its generation under `schema_version`,
/// an unstamped file generation 0, each generation loaded as its own type.
pub(crate) fn layout() -> Layout<Yaml> {
    Layout::new(Yaml::default())
        .root_key(STAMP)
        .unstamped(Unstamped::As(OLDEST))
        .at::<Gen0>(0)
        .at::<Gen1>(1)
        .at::<Document>(2)
}

#[cfg(test)]
#[path = "generations.test.rs"]
mod tests;
