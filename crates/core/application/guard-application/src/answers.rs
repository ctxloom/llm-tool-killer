//! The answers of `config show` and `config validate`, as serde types with
//! a `format` field: what a client reads. The JSON Schemas of both are
//! committed beside them ([`crate::schema`]) and held to these types by
//! the tests.

use coded_diagnostic::Diagnostic;
use command_rules::{Alignment, Background, CommandRule, Config, Mode, PathRule, Rule as Base};
use guard_ports::config::{ConfigSource, Generation, Inspected, Located, Span, Upgraded, Words};
use serde::Serialize;

use crate::{ConfigInvalid, Refused};

/// The answers' format generation: changes only when a field is removed or
/// changes meaning.
pub const FORMAT: u32 = 1;

/// `config show`: the effective rules of the nearest config, or, with none
/// found, that nothing is gated.
#[derive(Serialize, Debug, PartialEq)]
pub struct Show {
    pub format: u32,
    pub config_path: Option<String>,
    /// Whether a config was found, so rules gate at all.
    pub gating: bool,
    /// The stamp as written: null when unstamped. Absent with no config.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema_version: Option<Option<u32>>,
    /// The generation the file was written as, and whether the rules below
    /// are its migration to the current one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<GenerationAnswer>,
    /// Present when the file was written as the current generation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgraded: Option<UpgradedAnswer>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub defaults: Option<Defaults>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rules: Option<Vec<Rule>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_rules: Option<Vec<Rule>>,
}

/// The generation a config was written as.
#[derive(Serialize, Debug, PartialEq)]
pub struct GenerationAnswer {
    /// As written: 0 for a file with no stamp.
    pub found: u32,
    /// The generation every older one is migrated to, in memory.
    pub current: u32,
    /// Whether the file is older than `current`: read as its migration.
    pub migrated: bool,
}

impl From<Generation> for GenerationAnswer {
    fn from(generation: Generation) -> GenerationAnswer {
        GenerationAnswer {
            found: generation.found,
            current: generation.current,
            migrated: generation.migrated(),
        }
    }
}

/// A file replaced with its current generation (`--write-upgrades`).
#[derive(Serialize, Debug, PartialEq)]
pub struct UpgradedAnswer {
    pub from: u32,
    pub to: u32,
    /// Where the bytes it had were kept.
    pub backup: String,
}

pub(crate) fn upgraded_of(
    generation: Option<Generation>,
    upgraded: Option<Upgraded>,
) -> Option<UpgradedAnswer> {
    let (generation, upgraded) = generation.zip(upgraded)?;
    Some(UpgradedAnswer {
        from: generation.found,
        to: generation.current,
        backup: upgraded.backup,
    })
}

/// The defaults with every one filled in.
#[derive(Serialize, Debug, PartialEq)]
pub struct Defaults {
    /// The dialect when nothing else names one; null: the resolver's own.
    pub shell: Option<&'static str>,
    pub on_parse_error: &'static str,
    pub repeat_window_seconds: i64,
    pub repeat_delay_seconds: i64,
    /// Whether each denial is appended to the denial log.
    pub log_denials: bool,
}

/// One rule, every field effective.
#[derive(Serialize, Debug, PartialEq)]
pub struct Rule {
    /// Its place in its own list.
    pub index: usize,
    pub id: String,
    /// `command` or `path`.
    pub kind: &'static str,
    #[serde(rename = "match")]
    pub matching: Match,
    pub action: &'static str,
    pub mode: &'static str,
    pub message: String,
    pub suggest: String,
    /// A confirm rule's window and delay, resolved against the defaults.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_seconds: Option<i64>,
    /// The lines it occupies in the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<SpanAnswer>,
}

/// What a rule matches.
#[derive(Serialize, Debug, PartialEq)]
#[serde(untagged)]
pub enum Match {
    Command {
        command: Vec<String>,
        align: &'static str,
        args_any: Vec<String>,
        args_all: Vec<String>,
        unless: Vec<String>,
        backgrounded: bool,
        shells: Vec<&'static str>,
    },
    Path {
        path: Vec<String>,
    },
}

/// Lines, 1-based and inclusive.
#[derive(Serialize, Debug, PartialEq)]
pub struct SpanAnswer {
    pub start_line: u32,
    pub end_line: u32,
}

impl From<Span> for SpanAnswer {
    fn from(span: Span) -> SpanAnswer {
        SpanAnswer {
            start_line: span.start_line,
            end_line: span.end_line,
        }
    }
}

/// `config validate`: whether the nearest config loads, and every problem
/// it holds.
#[derive(Serialize, Debug, PartialEq)]
pub struct Validate {
    pub format: u32,
    pub config_path: Option<String>,
    pub valid: bool,
    /// The generation the file was written as; absent with no config. A
    /// file of an older one is migrated, which is no problem.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<GenerationAnswer>,
    /// Present when the file was written as the current generation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgraded: Option<UpgradedAnswer>,
    pub problems: Vec<Problem>,
}

/// One problem, placed.
#[derive(Serialize, Debug, PartialEq)]
pub struct Problem {
    /// Stable, listed in docs/codes.md.
    pub code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    /// Where in the document: `rules[1].match.command[0]`.
    pub path: String,
    pub line: u32,
    pub column: u32,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// The fix as a replacement over a span, where it is mechanical.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edit: Option<EditAnswer>,
}

/// A replacement over a span of the config's text, LSP-style: 1-based lines
/// and columns (in UTF-16 code units), the end exclusive; `text` replaces what the
/// span holds.
#[derive(Serialize, Debug, PartialEq)]
pub struct EditAnswer {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub text: String,
}

/// The nearest config's effective rules. A config that holds problems has
/// none to show: it is declined, naming how many (`validate` lists them).
pub fn show(
    source: &dyn ConfigSource,
    config: Option<&str>,
    upgrade: bool,
) -> Result<Show, Refused> {
    let Some(found) = source.inspect(config, upgrade).map_err(Refused::Failed)? else {
        return Ok(Show {
            format: FORMAT,
            config_path: None,
            gating: false,
            schema_version: None,
            generation: None,
            upgraded: None,
            defaults: None,
            rules: None,
            path_rules: None,
        });
    };
    let upgraded = upgraded_of(found.inspected.generation, found.upgraded);
    let Inspected {
        generation,
        schema_version,
        config,
        spans,
        problems,
    } = found.inspected;
    let Some(config) = config else {
        return Err(Refused::Declined(Box::new(ConfigInvalid {
            path: found.path,
            count: problems.len(),
        })));
    };
    let span = |list: &[Span], index: usize| list.get(index).copied().map(SpanAnswer::from);
    let Config {
        defaults,
        rules,
        path_rules,
    } = config;
    Ok(Show {
        format: FORMAT,
        config_path: Some(found.path),
        gating: true,
        schema_version: Some(schema_version),
        generation: generation.map(GenerationAnswer::from),
        upgraded,
        defaults: Some(Defaults {
            shell: defaults.shell.map(|shell| shell.name()),
            on_parse_error: defaults.on_parse_error.name(),
            repeat_window_seconds: defaults.repeat_window_seconds,
            repeat_delay_seconds: defaults.repeat_delay_seconds,
            log_denials: defaults.log_denials,
        }),
        rules: Some(
            rules
                .iter()
                .enumerate()
                .map(|(i, rule)| command_rule(i, rule, span(&spans.rules, i)))
                .collect(),
        ),
        path_rules: Some(
            path_rules
                .iter()
                .enumerate()
                .map(|(i, rule)| path_rule(i, rule, span(&spans.path_rules, i)))
                .collect(),
        ),
    })
}

fn mode_fields(rule: &Base) -> (&'static str, Option<i64>, Option<i64>) {
    match rule.mode {
        Mode::Enable => ("enable", None, None),
        Mode::Disable => ("disable", None, None),
        Mode::Confirm(c) => ("confirm", Some(c.window_seconds), Some(c.delay_seconds)),
    }
}

fn command_rule(index: usize, rule: &CommandRule, span: Option<SpanAnswer>) -> Rule {
    let (mode, window_seconds, delay_seconds) = mode_fields(&rule.rule);
    let sources = |patterns: &[command_rules::Pattern]| -> Vec<String> {
        patterns.iter().map(|p| p.source().to_string()).collect()
    };
    let matching = &rule.matching;
    Rule {
        index,
        id: rule.rule.id.clone(),
        kind: "command",
        matching: Match::Command {
            command: sources(&matching.command),
            align: match matching.align {
                Alignment::Subsequence => "subsequence",
                Alignment::Prefix => "prefix",
                Alignment::Exact => "exact",
            },
            args_any: sources(&matching.args_any),
            args_all: sources(&matching.args_all),
            unless: sources(&matching.unless),
            backgrounded: matching.backgrounded == Background::Required,
            shells: matching.shells.iter().map(|s| s.name()).collect(),
        },
        action: rule.rule.action.name(),
        mode,
        message: rule.rule.message.clone(),
        suggest: rule.rule.suggest.clone(),
        window_seconds,
        delay_seconds,
        span,
    }
}

fn path_rule(index: usize, rule: &PathRule, span: Option<SpanAnswer>) -> Rule {
    let (mode, window_seconds, delay_seconds) = mode_fields(&rule.rule);
    Rule {
        index,
        id: rule.rule.id.clone(),
        kind: "path",
        matching: Match::Path {
            path: rule.path.clone(),
        },
        action: rule.rule.action.name(),
        mode,
        message: rule.rule.message.clone(),
        suggest: rule.rule.suggest.clone(),
        window_seconds,
        delay_seconds,
        span,
    }
}

/// Whether the nearest config loads, with every problem in it said in
/// `words`. No config is valid: nothing is gated.
pub fn validate(
    source: &dyn ConfigSource,
    words: &dyn Words,
    config: Option<&str>,
    upgrade: bool,
) -> Result<Validate, Refused> {
    let Some(found) = source.inspect(config, upgrade).map_err(Refused::Failed)? else {
        return Ok(Validate {
            format: FORMAT,
            config_path: None,
            valid: true,
            generation: None,
            upgraded: None,
            problems: Vec::new(),
        });
    };
    let problems: Vec<Problem> = found
        .inspected
        .problems
        .iter()
        .map(|located| problem(located, words))
        .collect();
    Ok(Validate {
        format: FORMAT,
        config_path: Some(found.path),
        valid: problems.is_empty(),
        generation: found.inspected.generation.map(GenerationAnswer::from),
        upgraded: upgraded_of(found.inspected.generation, found.upgraded),
        problems,
    })
}

fn problem(located: &Located, words: &dyn Words) -> Problem {
    let diagnostic: &dyn Diagnostic = &*located.diagnostic;
    Problem {
        code: diagnostic.code().to_string(),
        rule_id: located.rule_id.clone(),
        path: located.path.clone(),
        line: located.line,
        column: located.column,
        message: words.message(diagnostic),
        fix: words.fix(diagnostic),
        edit: located.edit.as_ref().map(|edit| EditAnswer {
            line: edit.line,
            column: edit.column,
            end_line: edit.end_line,
            end_column: edit.end_column,
            text: edit.text.clone(),
        }),
    }
}

#[cfg(test)]
#[path = "answers.test.rs"]
mod tests;
