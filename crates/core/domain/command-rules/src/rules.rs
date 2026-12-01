//! A config's rules, validated: every field resolved to what it means
//! (the action's default, the alignment the action takes, a confirm rule's
//! window and delay), made from the document as Go's normalizeAndValidate
//! makes it, in Go's order, so the first refusal is Go's.

use command_graph::Shell;

use crate::document::{
    CommandMatchDocument, CommandRuleDocument, DefaultsDocument, Document, PathRuleDocument,
};
use crate::{valid_glob, At, ConfigError, List, Pattern, PatternError, Problem};

/// A config, validated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub defaults: Defaults,
    pub rules: Vec<CommandRule>,
    pub path_rules: Vec<PathRule>,
}

/// What applies when no rule says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defaults {
    /// The dialect when nothing else names one; none: the resolver's
    /// own fallbacks.
    pub shell: Option<Shell>,
    /// What a command that does not parse is decided as (allow unless
    /// written).
    pub on_parse_error: Action,
    /// A confirm rule's window when it names none; 0 for none.
    pub repeat_window_seconds: i64,
    /// A confirm rule's delay when it names none; 0 for none.
    pub repeat_delay_seconds: i64,
    /// Whether each denial is appended to the denial log (`.ltk/denials.jsonl`).
    pub log_denials: bool,
}

/// What a rule (or the parse-error default) decides.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Allow,
    Deny,
}

impl Action {
    /// The action as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Action::Allow => "allow",
            Action::Deny => "deny",
        }
    }
}

/// How firmly a rule fires.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Fires, and its denial cannot be lifted (the default).
    Enable,
    /// Fires, and a repeat of the command inside the window lifts it.
    Confirm(Confirm),
    /// Kept in the file, never matches.
    Disable,
}

/// A confirm rule's window and delay, resolved against the defaults.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub window_seconds: i64,
    pub delay_seconds: i64,
}

/// What every rule carries, whatever it matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub id: String,
    pub action: Action,
    pub mode: Mode,
    pub message: String,
    pub suggest: String,
}

/// A command rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandRule {
    pub rule: Rule,
    pub matching: CommandMatch,
}

/// The conditions a command must meet, all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandMatch {
    /// `[program, operand...]`.
    pub command: Vec<Pattern>,
    /// How the operand patterns line up, resolved: the written one, else
    /// the action's.
    pub align: Alignment,
    pub args_any: Vec<Pattern>,
    pub args_all: Vec<Pattern>,
    pub unless: Vec<Pattern>,
    pub backgrounded: Background,
    pub shells: Vec<Shell>,
}

/// How a command rule's operand patterns line up with the operands.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Alignment {
    /// In order, not necessarily leading or contiguous: a deny's.
    Subsequence,
    /// Pattern i against operand i from the first: an allow's default.
    Prefix,
    /// The command is exactly the pattern: allow only.
    Exact,
}

impl Alignment {
    /// The alignment as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Alignment::Subsequence => "subsequence",
            Alignment::Prefix => "prefix",
            Alignment::Exact => "exact",
        }
    }
}

/// Whether a command rule asks the command to be detached from the
/// session (a trailing `&`, or nohup, setsid or disown).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Background {
    /// `backgrounded: true`.
    Required,
    /// No constraint: absent, or `false`.
    Either,
}

/// A file-edit rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathRule {
    pub rule: Rule,
    /// Doublestar globs, a trailing `/` for a subtree, or
    /// [`crate::SUBMODULES`], as written.
    pub path: Vec<String>,
}

impl Config {
    /// The built-in config when none is found: no rules, and the defaults'
    /// own defaults (Go's `rules.Empty`).
    pub fn empty() -> Config {
        Config {
            defaults: Defaults {
                shell: None,
                on_parse_error: Action::Allow,
                repeat_window_seconds: 0,
                repeat_delay_seconds: 0,
                log_denials: false,
            },
            rules: Vec::new(),
            path_rules: Vec::new(),
        }
    }

    /// The config `document` writes, or the first refusal Go makes of it:
    /// its seconds read first (where Go's decode reads them), then the
    /// defaults, then each command rule and each path rule in order, ids
    /// unique across both lists.
    pub fn from_document(document: Document) -> Result<Config, ConfigError> {
        let Document {
            defaults,
            rules,
            path_rules,
            ..
        } = document;
        let defaults = defaults.unwrap_or_default();
        let rules = rules.unwrap_or_default();
        let path_rules = path_rules.unwrap_or_default();
        let seconds = Seconds::read(&defaults, &rules, &path_rules)?;
        let defaults = validate_defaults(defaults, &seconds)?;
        let mut ids = Vec::new();
        let rules = rules
            .into_iter()
            .enumerate()
            .map(|(index, rule)| command_rule(rule, index, &mut ids, &defaults, &seconds))
            .collect::<Result<_, _>>()?;
        let path_rules = path_rules
            .into_iter()
            .enumerate()
            .map(|(index, rule)| path_rule(rule, index, &mut ids, &defaults, &seconds))
            .collect::<Result<_, _>>()?;
        Ok(Config {
            defaults,
            rules,
            path_rules,
        })
    }
}

/// Every seconds field of the document, read as decimal integers.
struct Seconds {
    window: i64,
    delay: i64,
    /// Each command rule's window and delay, then each path rule's.
    rules: Vec<(i64, i64)>,
    path_rules: Vec<(i64, i64)>,
}

impl Seconds {
    fn read(
        defaults: &DefaultsDocument,
        rules: &[CommandRuleDocument],
        path_rules: &[PathRuleDocument],
    ) -> Result<Seconds, ConfigError> {
        let default = |field: &'static str, text: &Option<String>| {
            seconds(text).map_err(|problem| ConfigError {
                at: At::Defaults { field },
                problem,
            })
        };
        let window = default("repeat_window_seconds", &defaults.repeat_window_seconds)?;
        let delay = default("repeat_delay_seconds", &defaults.repeat_delay_seconds)?;
        let pair = |list: List,
                    index: usize,
                    id: &Option<String>,
                    window: &Option<String>,
                    delay: &Option<String>| {
            let at = |field: &str| At::Rule {
                list,
                index,
                id: id.clone().unwrap_or_default(),
                field: field.to_string(),
            };
            let window = seconds(window).map_err(|problem| ConfigError {
                at: at("window_seconds"),
                problem,
            })?;
            let delay = seconds(delay).map_err(|problem| ConfigError {
                at: at("delay_seconds"),
                problem,
            })?;
            Ok::<_, ConfigError>((window, delay))
        };
        let rules = rules
            .iter()
            .enumerate()
            .map(|(i, r)| pair(List::Rules, i, &r.id, &r.window_seconds, &r.delay_seconds))
            .collect::<Result<_, _>>()?;
        let path_rules = path_rules
            .iter()
            .enumerate()
            .map(|(i, r)| {
                pair(
                    List::PathRules,
                    i,
                    &r.id,
                    &r.window_seconds,
                    &r.delay_seconds,
                )
            })
            .collect::<Result<_, _>>()?;
        Ok(Seconds {
            window,
            delay,
            rules,
            path_rules,
        })
    }
}

/// Seconds as written: none is 0; else a decimal integer with no leading
/// zero (and no sign but `-`).
pub(crate) fn seconds(text: &Option<String>) -> Result<i64, Problem> {
    let Some(text) = text else {
        return Ok(0);
    };
    let digits = text.strip_prefix('-').unwrap_or(text);
    let decimal = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'));
    match decimal {
        true => text
            .parse()
            .map_err(|_| Problem::NotAnInteger { text: text.clone() }),
        false => Err(Problem::NotAnInteger { text: text.clone() }),
    }
}

/// An action as written, or the refusal of it.
pub(crate) fn action(text: &str) -> Result<Action, Problem> {
    match text {
        "allow" => Ok(Action::Allow),
        "deny" => Ok(Action::Deny),
        _ => Err(Problem::InvalidAction {
            value: text.to_string(),
        }),
    }
}

pub(crate) fn shell(text: &str) -> Result<Shell, Problem> {
    text.parse().map_err(|_| Problem::InvalidShell {
        value: text.to_string(),
    })
}

fn validate_defaults(
    defaults: DefaultsDocument,
    seconds: &Seconds,
) -> Result<Defaults, ConfigError> {
    let at = |field| {
        move |problem| ConfigError {
            at: At::Defaults { field },
            problem,
        }
    };
    let on_parse_error = match defaults.on_parse_error.as_deref() {
        None | Some("") => Action::Allow,
        Some(text) => action(text).map_err(at("on_parse_error"))?,
    };
    let shell = match defaults.shell.as_deref() {
        None | Some("") => None,
        Some(text) => Some(shell(text).map_err(at("shell"))?),
    };
    Ok(Defaults {
        shell,
        on_parse_error,
        repeat_window_seconds: seconds.window,
        repeat_delay_seconds: seconds.delay,
        log_denials: defaults.log_denials.unwrap_or(false),
    })
}

/// What every rule writes, whatever it matches.
struct Base {
    action: Option<String>,
    message: Option<String>,
    suggest: Option<String>,
    mode: Option<String>,
}

/// A rule's place, for its refusals.
struct Place {
    list: List,
    index: usize,
    id: String,
}

impl Place {
    fn at(&self, field: impl Into<String>) -> impl Fn(Problem) -> ConfigError + '_ {
        let field = field.into();
        move |problem| ConfigError {
            at: At::Rule {
                list: self.list,
                index: self.index,
                id: self.id.clone(),
                field: field.clone(),
            },
            problem,
        }
    }
}

/// The base of a rule validated as Go's validateRuleBase validates it:
/// its id present and unique, its action and mode, a confirm rule's
/// window and delay, an enabled deny explained.
fn rule(
    base: Base,
    place: &Place,
    ids: &mut Vec<String>,
    defaults: &Defaults,
    (window, delay): (i64, i64),
) -> Result<Rule, ConfigError> {
    if place.id.is_empty() {
        return Err(place.at("id")(Problem::MissingId));
    }
    if ids.contains(&place.id) {
        return Err(place.at("id")(Problem::DuplicateId));
    }
    ids.push(place.id.clone());
    let action = match base.action.as_deref() {
        None | Some("") => Action::Deny,
        Some(text) => action(text).map_err(place.at("action"))?,
    };
    let mode = match base.mode.as_deref() {
        None | Some("") | Some("enable") => Mode::Enable,
        Some("disable") => Mode::Disable,
        Some("confirm") => {
            Mode::Confirm(confirm(defaults, window, delay).map_err(place.at("mode"))?)
        }
        Some(text) => {
            return Err(place.at("mode")(Problem::InvalidMode {
                value: text.to_string(),
            }))
        }
    };
    let message = base.message.unwrap_or_default();
    let suggest = base.suggest.unwrap_or_default();
    if mode != Mode::Disable
        && action == Action::Deny
        && message.trim().is_empty()
        && suggest.trim().is_empty()
    {
        return Err(place.at("message")(Problem::DenyUnexplained));
    }
    Ok(Rule {
        id: place.id.clone(),
        action,
        mode,
        message,
        suggest,
    })
}

/// A confirm rule's window and delay: its own when positive, else the
/// defaults'; a window above 0 and within the cap, a delay below it.
pub(crate) fn confirm(defaults: &Defaults, window: i64, delay: i64) -> Result<Confirm, Problem> {
    let window = if window > 0 {
        window
    } else {
        defaults.repeat_window_seconds
    };
    let delay = if delay > 0 {
        delay
    } else {
        defaults.repeat_delay_seconds
    };
    if window <= 0 {
        return Err(Problem::ConfirmNeedsWindow);
    }
    if window > crate::MAX_CONFIRM_WINDOW_SECONDS {
        return Err(Problem::ConfirmWindowTooLong { window });
    }
    // A delay of 0 is none, and the window is past 0 here.
    if delay >= window {
        return Err(Problem::DelayNotBelowWindow { delay, window });
    }
    Ok(Confirm {
        window_seconds: window,
        delay_seconds: delay,
    })
}

fn command_rule(
    document: CommandRuleDocument,
    index: usize,
    ids: &mut Vec<String>,
    defaults: &Defaults,
    seconds: &Seconds,
) -> Result<CommandRule, ConfigError> {
    let place = Place {
        list: List::Rules,
        index,
        id: document.id.unwrap_or_default(),
    };
    let base = Base {
        action: document.action,
        message: document.message,
        suggest: document.suggest,
        mode: document.mode,
    };
    let rule = rule(base, &place, ids, defaults, seconds.rules[index])?;
    let matching = command_match(document.matching.unwrap_or_default(), rule.action, &place)?;
    Ok(CommandRule { rule, matching })
}

/// A command rule's match validated as Go's validateCommandMatch: some
/// condition, known shells, the alignment the action takes, every pattern
/// compiled (field by field), no option-leading operand, and an allow
/// purely positional.
fn command_match(
    document: CommandMatchDocument,
    action: Action,
    place: &Place,
) -> Result<CommandMatch, ConfigError> {
    let CommandMatchDocument {
        command,
        align,
        args_any,
        args_all,
        unless,
        backgrounded,
        shells,
    } = document;
    let (command, args_any, args_all, unless) = (
        command.unwrap_or_default(),
        args_any.unwrap_or_default(),
        args_all.unwrap_or_default(),
        unless.unwrap_or_default(),
    );
    let shells = shells.unwrap_or_default();
    let backgrounded = match backgrounded {
        Some(true) => Background::Required,
        _ => Background::Either,
    };
    let conditions = !command.is_empty()
        || !args_any.is_empty()
        || !args_all.is_empty()
        || !unless.is_empty()
        || !shells.is_empty()
        || backgrounded == Background::Required;
    if !conditions {
        return Err(place.at("match")(Problem::NoConditions));
    }
    let shells = shells
        .iter()
        .map(|text| shell(text))
        .collect::<Result<Vec<_>, _>>()
        .map_err(place.at("match.shells"))?;
    let align =
        alignment(align.as_deref(), action, command.is_empty()).map_err(place.at("match.align"))?;
    let compiled = |field: &str, sources: &[String]| {
        sources
            .iter()
            .enumerate()
            .map(|(i, source)| {
                Pattern::compile(source).map_err(|error| {
                    place.at(format!("{field}[{i}]"))(match error {
                        PatternError::Empty => Problem::EmptyPattern,
                        PatternError::TooLong => Problem::PatternTooLong,
                        PatternError::Invalid { detail } => Problem::InvalidPattern {
                            pattern: source.clone(),
                            detail,
                        },
                    })
                })
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let command = compiled("match.command", &command)?;
    let args_any = compiled("match.args_any", &args_any)?;
    let args_all = compiled("match.args_all", &args_all)?;
    let unless = compiled("match.unless", &unless)?;
    if let Some((i, option)) = command
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, p)| p.leads_with_option())
    {
        return Err(place.at(format!("match.command[{i}]"))(
            Problem::OptionInCommand {
                pattern: option.source().to_string(),
            },
        ));
    }
    if action == Action::Allow {
        if !args_any.is_empty() {
            return Err(place.at("match.args_any")(Problem::ArgsOnAllow));
        }
        if !args_all.is_empty() {
            return Err(place.at("match.args_all")(Problem::ArgsOnAllow));
        }
    }
    Ok(CommandMatch {
        command,
        align,
        args_any,
        args_all,
        unless,
        backgrounded,
        shells,
    })
}

/// The alignment written, refused if unknown, without a command, or not
/// the action's; the action's own when none is written.
pub(crate) fn alignment(
    written: Option<&str>,
    action: Action,
    no_command: bool,
) -> Result<Alignment, Problem> {
    let align = match written {
        None | Some("") => {
            return Ok(match action {
                Action::Allow => Alignment::Prefix,
                Action::Deny => Alignment::Subsequence,
            })
        }
        Some("subsequence") => Alignment::Subsequence,
        Some("prefix") => Alignment::Prefix,
        Some("exact") => Alignment::Exact,
        Some(text) => {
            return Err(Problem::InvalidAlignment {
                value: text.to_string(),
            })
        }
    };
    if no_command {
        return Err(Problem::AlignmentNeedsCommand);
    }
    if (action == Action::Allow) == (align == Alignment::Subsequence) {
        return Err(Problem::AlignmentForAction {
            align: align.name().to_string(),
            action: action.name().to_string(),
        });
    }
    Ok(align)
}

fn path_rule(
    document: PathRuleDocument,
    index: usize,
    ids: &mut Vec<String>,
    defaults: &Defaults,
    seconds: &Seconds,
) -> Result<PathRule, ConfigError> {
    let place = Place {
        list: List::PathRules,
        index,
        id: document.id.unwrap_or_default(),
    };
    let base = Base {
        action: document.action,
        message: document.message,
        suggest: document.suggest,
        mode: document.mode,
    };
    let rule = rule(base, &place, ids, defaults, seconds.path_rules[index])?;
    let path = document.matching.and_then(|m| m.path).unwrap_or_default();
    let at = place.at("match.path");
    if path.is_empty() {
        return Err(at(Problem::NoConditions));
    }
    for pattern in &path {
        if pattern.is_empty() {
            return Err(at(Problem::EmptyPattern));
        }
        if pattern != crate::SUBMODULES && !valid_glob(pattern.trim_end_matches('/')) {
            return Err(at(Problem::InvalidGlob {
                pattern: pattern.clone(),
            }));
        }
    }
    Ok(PathRule { rule, path })
}

#[cfg(test)]
#[path = "rules.test.rs"]
mod tests;
