//! Every problem a config holds, not only the first: the checks of
//! [`Config::from_document`], run on past each failure and in the same
//! order, so the first problem found is that method's refusal. A check that
//! needs what an earlier failure left unknown (an action that does not
//! read, a mode that does not read) is skipped rather than guessed.

use crate::document::{
    CommandMatchDocument, CommandRuleDocument, DefaultsDocument, Document, PathRuleDocument,
};
use crate::rules::{alignment, confirm, seconds};
use crate::{
    valid_glob, Action, At, Config, ConfigError, Defaults, List, Pattern, PatternError, Problem,
};

impl Config {
    /// Every refusal `document` earns, in the order [`Config::from_document`]
    /// would find them: its first is that method's refusal.
    pub fn problems(document: &Document) -> Vec<ConfigError> {
        let mut found = Collector::default();
        let defaults_document = document.defaults.clone().unwrap_or_default();
        let rules = document.rules.as_deref().unwrap_or_default();
        let path_rules = document.path_rules.as_deref().unwrap_or_default();
        let defaults_seconds = found.defaults_seconds(&defaults_document);
        let rule_seconds: Vec<(i64, i64)> = rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                found.rule_seconds(List::Rules, i, &r.id, &r.window_seconds, &r.delay_seconds)
            })
            .collect();
        let path_seconds: Vec<(i64, i64)> = path_rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                found.rule_seconds(
                    List::PathRules,
                    i,
                    &r.id,
                    &r.window_seconds,
                    &r.delay_seconds,
                )
            })
            .collect();
        let defaults = found.defaults(defaults_document, defaults_seconds);
        for (index, rule) in rules.iter().enumerate() {
            found.command_rule(rule, index, &defaults, rule_seconds[index]);
        }
        for (index, rule) in path_rules.iter().enumerate() {
            found.path_rule(rule, index, &defaults, path_seconds[index]);
        }
        found.problems
    }
}

#[derive(Default)]
struct Collector {
    problems: Vec<ConfigError>,
    ids: Vec<String>,
}

/// A rule's place, for its problems.
struct Place {
    list: List,
    index: usize,
    id: String,
}

impl Place {
    fn at(&self, field: impl Into<String>) -> At {
        At::Rule {
            list: self.list,
            index: self.index,
            id: self.id.clone(),
            field: field.into(),
        }
    }
}

/// What every rule writes, whatever it matches.
struct Base<'a> {
    action: &'a Option<String>,
    message: &'a Option<String>,
    suggest: &'a Option<String>,
    mode: &'a Option<String>,
}

impl Collector {
    fn push(&mut self, at: At, problem: Problem) {
        self.problems.push(ConfigError { at, problem });
    }

    /// `text` as seconds; 0, and a problem, when it is none.
    fn read_seconds(&mut self, at: At, text: &Option<String>) -> i64 {
        seconds(text).unwrap_or_else(|problem| {
            self.push(at, problem);
            0
        })
    }

    fn defaults_seconds(&mut self, defaults: &DefaultsDocument) -> (i64, i64) {
        let window = self.read_seconds(
            At::Defaults {
                field: "repeat_window_seconds",
            },
            &defaults.repeat_window_seconds,
        );
        let delay = self.read_seconds(
            At::Defaults {
                field: "repeat_delay_seconds",
            },
            &defaults.repeat_delay_seconds,
        );
        (window, delay)
    }

    fn rule_seconds(
        &mut self,
        list: List,
        index: usize,
        id: &Option<String>,
        window: &Option<String>,
        delay: &Option<String>,
    ) -> (i64, i64) {
        let place = Place {
            list,
            index,
            id: id.clone().unwrap_or_default(),
        };
        let window = self.read_seconds(place.at("window_seconds"), window);
        let delay = self.read_seconds(place.at("delay_seconds"), delay);
        (window, delay)
    }

    fn defaults(&mut self, document: DefaultsDocument, (window, delay): (i64, i64)) -> Defaults {
        let at = |field| At::Defaults { field };
        let on_parse_error = match document.on_parse_error.as_deref() {
            None | Some("") => Action::Allow,
            Some(text) => crate::rules::action(text).unwrap_or_else(|problem| {
                self.push(at("on_parse_error"), problem);
                Action::Allow
            }),
        };
        let shell = match document.shell.as_deref() {
            None | Some("") => None,
            Some(text) => crate::rules::shell(text)
                .map_err(|problem| self.push(at("shell"), problem))
                .ok(),
        };
        Defaults {
            shell,
            on_parse_error,
            repeat_window_seconds: window,
            repeat_delay_seconds: delay,
            log_denials: document.log_denials.unwrap_or(false),
        }
    }

    /// A rule's id, action and mode, as Go's validateRuleBase checks them:
    /// the action when it reads.
    fn base(
        &mut self,
        base: Base,
        place: &Place,
        defaults: &Defaults,
        (window, delay): (i64, i64),
    ) -> Option<Action> {
        if place.id.is_empty() {
            self.push(place.at("id"), Problem::MissingId);
        } else if self.ids.contains(&place.id) {
            self.push(place.at("id"), Problem::DuplicateId);
        } else {
            self.ids.push(place.id.clone());
        }
        let action = match base.action.as_deref() {
            None | Some("") => Some(Action::Deny),
            Some(text) => crate::rules::action(text)
                .map_err(|problem| self.push(place.at("action"), problem))
                .ok(),
        };
        let mode_reads = match base.mode.as_deref() {
            None | Some("") | Some("enable") | Some("disable") => true,
            Some("confirm") => {
                if let Err(problem) = confirm(defaults, window, delay) {
                    self.push(place.at("mode"), problem);
                }
                true
            }
            Some(text) => {
                self.push(
                    place.at("mode"),
                    Problem::InvalidMode {
                        value: text.to_string(),
                    },
                );
                false
            }
        };
        let blank = |text: &Option<String>| text.as_deref().unwrap_or_default().trim().is_empty();
        if mode_reads
            && base.mode.as_deref() != Some("disable")
            && action == Some(Action::Deny)
            && blank(base.message)
            && blank(base.suggest)
        {
            self.push(place.at("message"), Problem::DenyUnexplained);
        }
        action
    }

    fn command_rule(
        &mut self,
        document: &CommandRuleDocument,
        index: usize,
        defaults: &Defaults,
        seconds: (i64, i64),
    ) {
        let place = Place {
            list: List::Rules,
            index,
            id: document.id.clone().unwrap_or_default(),
        };
        let base = Base {
            action: &document.action,
            message: &document.message,
            suggest: &document.suggest,
            mode: &document.mode,
        };
        let action = self.base(base, &place, defaults, seconds);
        let empty = CommandMatchDocument::default();
        self.command_match(document.matching.as_ref().unwrap_or(&empty), action, &place);
    }

    fn command_match(
        &mut self,
        document: &CommandMatchDocument,
        action: Option<Action>,
        place: &Place,
    ) {
        let list = |field: &Option<Vec<String>>| field.as_deref().unwrap_or_default().to_vec();
        let (command, args_any, args_all, unless, shells) = (
            list(&document.command),
            list(&document.args_any),
            list(&document.args_all),
            list(&document.unless),
            list(&document.shells),
        );
        let background = document.backgrounded == Some(true);
        if command.is_empty()
            && args_any.is_empty()
            && args_all.is_empty()
            && unless.is_empty()
            && shells.is_empty()
            && !background
        {
            self.push(place.at("match"), Problem::NoConditions);
            return;
        }
        for text in &shells {
            if let Err(problem) = crate::rules::shell(text) {
                self.push(place.at("match.shells"), problem);
            }
        }
        if let Some(action) = action {
            if let Err(problem) = alignment(document.align.as_deref(), action, command.is_empty()) {
                self.push(place.at("match.align"), problem);
            }
        }
        let command_patterns = self.compiled(place, "match.command", &command);
        self.compiled(place, "match.args_any", &args_any);
        self.compiled(place, "match.args_all", &args_all);
        self.compiled(place, "match.unless", &unless);
        for (i, pattern) in command_patterns.iter().enumerate().skip(1) {
            if let Some(pattern) = pattern.as_ref().filter(|p| p.leads_with_option()) {
                self.push(
                    place.at(format!("match.command[{i}]")),
                    Problem::OptionInCommand {
                        pattern: pattern.source().to_string(),
                    },
                );
            }
        }
        if action == Some(Action::Allow) {
            if !args_any.is_empty() {
                self.push(place.at("match.args_any"), Problem::ArgsOnAllow);
            }
            if !args_all.is_empty() {
                self.push(place.at("match.args_all"), Problem::ArgsOnAllow);
            }
        }
    }

    /// Each of `sources` compiled, a problem for each that does not.
    fn compiled(&mut self, place: &Place, field: &str, sources: &[String]) -> Vec<Option<Pattern>> {
        sources
            .iter()
            .enumerate()
            .map(|(i, source)| match Pattern::compile(source) {
                Ok(pattern) => Some(pattern),
                Err(error) => {
                    self.push(
                        place.at(format!("{field}[{i}]")),
                        match error {
                            PatternError::Empty => Problem::EmptyPattern,
                            PatternError::TooLong => Problem::PatternTooLong,
                            PatternError::Invalid { detail } => Problem::InvalidPattern {
                                pattern: source.clone(),
                                detail,
                            },
                        },
                    );
                    None
                }
            })
            .collect()
    }

    fn path_rule(
        &mut self,
        document: &PathRuleDocument,
        index: usize,
        defaults: &Defaults,
        seconds: (i64, i64),
    ) {
        let place = Place {
            list: List::PathRules,
            index,
            id: document.id.clone().unwrap_or_default(),
        };
        let base = Base {
            action: &document.action,
            message: &document.message,
            suggest: &document.suggest,
            mode: &document.mode,
        };
        self.base(base, &place, defaults, seconds);
        let path = document
            .matching
            .as_ref()
            .and_then(|m| m.path.as_deref())
            .unwrap_or_default();
        if path.is_empty() {
            self.push(place.at("match.path"), Problem::NoConditions);
        }
        for pattern in path {
            if pattern.is_empty() {
                self.push(place.at("match.path"), Problem::EmptyPattern);
            } else if pattern != crate::SUBMODULES && !valid_glob(pattern.trim_end_matches('/')) {
                self.push(
                    place.at("match.path"),
                    Problem::InvalidGlob {
                        pattern: pattern.clone(),
                    },
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "collect.test.rs"]
mod tests;
