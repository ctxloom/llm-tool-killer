//! `check`: would this command (or this file edit) be blocked? The answer
//! is Go's `{decision, message, suggestion, analyzed, parse_error}` with
//! the rule that decided it, how it decides, which dialect parsed the
//! command, which config decided and what was worth warning of.

use std::str::FromStr;

use coded_diagnostic::Diagnostic;
use command_graph::Shell;
use command_rules::Mode;
use guard_ports::config::{RulesSource, Submodules, Unloaded, Words};
use guard_ports::{Environment, Frontend, WrapperExpander};
use serde::Serialize;

use crate::decide::{Decider, Force, Target, Verdict};
use crate::{Refused, UnknownShell, FORMAT};

/// What `check` decides with.
pub struct Wiring<'a> {
    pub rules: &'a dyn RulesSource,
    pub submodules: &'a dyn Submodules,
    pub frontends: &'a [&'a dyn Frontend],
    pub wrappers: &'a dyn WrapperExpander,
    pub environment: &'a dyn Environment,
    pub words: &'a dyn Words,
    /// Where a denial is logged, when the config asks for it.
    pub denials: Option<crate::Denials<'a>>,
}

/// What is asked.
#[derive(Copy, Clone, Debug)]
pub struct CheckRequest<'a> {
    pub target: Target<'a>,
    /// `--config`: the file to read, else the nearest is searched for.
    pub config: Option<&'a str>,
    /// `--shell`, as written.
    pub shell: Option<&'a str>,
    /// `--write-upgrades`: an older generation of the config is written as
    /// the current one first (a backup kept).
    pub upgrade: bool,
}

/// The answer of `check`.
#[derive(Serialize, Debug, PartialEq)]
pub struct Check {
    pub format: u32,
    /// `allow` or `deny`.
    pub decision: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub suggestion: String,
    /// False when the decision was reached without fully parsing the
    /// command: nothing could be checked, which is not "nothing matched".
    pub analyzed: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub parse_error: String,
    /// The rule that denied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_id: Option<String>,
    /// Its place in its own list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_index: Option<usize>,
    /// `command` or `path`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_kind: Option<&'static str>,
    /// `enable` or `confirm` (a disabled rule never decides).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<&'static str>,
    /// Whether a repeat of the call inside the window lifts the denial.
    pub confirmable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_seconds: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delay_seconds: Option<i64>,
    /// The dialect the command was parsed as; absent for a file edit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell: Option<&'static str>,
    /// The config that decided; null when none was found.
    pub config_path: Option<String>,
    /// The generation it was written as; absent when none was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generation: Option<crate::answers::GenerationAnswer>,
    /// Present when the file was written as the current generation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upgraded: Option<crate::answers::UpgradedAnswer>,
    /// Whether a config was found, so rules gate at all.
    pub gating: bool,
    pub warnings: Vec<Warning>,
}

/// Something worth knowing about how the answer was reached.
#[derive(Serialize, Debug, PartialEq)]
pub struct Warning {
    pub code: String,
    pub message: String,
}

/// An answer, and what is said beside it (on stderr): the note that no
/// config was found, and each warning.
#[derive(Debug)]
pub struct Checked {
    pub answer: Check,
    pub note: Option<Box<dyn Diagnostic>>,
    pub warnings: Vec<Box<dyn Diagnostic>>,
}

/// Append a denial to the denial log when the config asks for it. A log that
/// cannot be written is a note, never a different decision.
fn log_denial(
    request: &CheckRequest<'_>,
    config: &command_rules::Config,
    answer: &Check,
    wiring: &Wiring<'_>,
) -> Option<Box<dyn Diagnostic>> {
    let denials = wiring.denials.as_ref()?;
    if answer.decision != "deny" || !config.defaults.log_denials {
        return None;
    }
    let (kind, text) = match request.target {
        Target::Command(command) => ("command", command),
        Target::Path(path) => ("path", path),
    };
    let record = crate::DenialRecord {
        time: crate::rfc3339(denials.clock.now_seconds()),
        rule_id: answer.rule_id.clone(),
        kind: kind.to_string(),
        decision: "deny".to_string(),
        shell: answer.shell.map(str::to_string),
        command: crate::masked_and_cut(text),
    };
    let path = crate::log_path(answer.config_path.as_deref());
    crate::append_denial(denials, &path, &record)
        .err()
        .map(|why| {
            Box::new(crate::DenialNotLogged {
                detail: wiring.words.message(&*why),
            }) as Box<dyn Diagnostic>
        })
}

/// Decide `request` against the config its rules source gives.
pub fn check(request: CheckRequest<'_>, wiring: &Wiring<'_>) -> Result<Checked, Refused> {
    let force = match request.shell {
        None | Some("") => None,
        Some(text) => Some(Shell::from_str(text).map_err(|_| {
            Refused::Declined(Box::new(UnknownShell {
                value: text.to_string(),
            }))
        })?),
    };
    let loaded = wiring
        .rules
        .load(request.config, request.upgrade)
        .map_err(|why| match why {
            Unloaded::Failed(why) => Refused::Failed(why),
            Unloaded::Declined(why) => Refused::Declined(why),
        })?;
    let mut config = loaded.config;
    let submodules = wiring.submodules.paths().map_err(Refused::Failed)?;
    config
        .expand_submodules(&submodules)
        .map_err(|why| Refused::Failed(Box::new(why)))?;
    let decider = Decider {
        config: &config,
        force: Force(force),
        frontends: wiring.frontends,
        wrappers: wiring.wrappers,
        environment: wiring.environment,
        words: wiring.words,
    };
    let verdict = decider.decide(request.target);
    let generation = loaded.generation;
    let upgraded = crate::answers::upgraded_of(generation, loaded.upgraded);
    let (mut answer, warnings) = answer_of(&config, verdict, loaded.path, wiring.words);
    let mut warnings = warnings;
    if let Some(note) = log_denial(&request, &config, &answer, wiring) {
        warnings.push(note);
    }
    answer.generation = generation.map(crate::answers::GenerationAnswer::from);
    answer.upgraded = upgraded;
    Ok(Checked {
        answer,
        note: loaded.note,
        warnings,
    })
}

fn answer_of(
    config: &command_rules::Config,
    verdict: Verdict,
    config_path: Option<String>,
    words: &dyn Words,
) -> (Check, Vec<Box<dyn Diagnostic>>) {
    let Verdict {
        allow,
        reason,
        suggest,
        unanalyzed,
        parse_error,
        denial,
        shell,
        warnings,
        panicked: _,
    } = verdict;
    let warned: Vec<Warning> = warnings
        .iter()
        .map(|w| Warning {
            code: w.code().to_string(),
            message: words.message(&**w),
        })
        .collect();
    let place = denial.as_ref().and_then(|d| {
        let rules = config.rules.iter().position(|r| r.rule.id == d.rule_id);
        let paths = config
            .path_rules
            .iter()
            .position(|r| r.rule.id == d.rule_id);
        rules
            .map(|i| (i, "command", config.rules[i].rule.mode))
            .or_else(|| paths.map(|i| (i, "path", config.path_rules[i].rule.mode)))
    });
    let mode = place.map(|(_, _, mode)| match mode {
        Mode::Enable => "enable",
        Mode::Confirm(_) => "confirm",
        Mode::Disable => "disable",
    });
    let confirm = denial.as_ref().and_then(|d| d.confirm);
    let answer = Check {
        format: FORMAT,
        decision: if allow { "allow" } else { "deny" },
        message: if allow { String::new() } else { reason },
        suggestion: if allow { String::new() } else { suggest },
        analyzed: !unanalyzed,
        parse_error,
        rule_id: denial.map(|d| d.rule_id),
        rule_index: place.map(|(i, _, _)| i),
        rule_kind: place.map(|(_, kind, _)| kind),
        mode,
        confirmable: confirm.is_some(),
        window_seconds: confirm.map(|c| c.window_seconds),
        delay_seconds: confirm.map(|c| c.delay_seconds),
        shell: shell.map(Shell::name),
        gating: config_path.is_some(),
        config_path,
        generation: None,
        upgraded: None,
        warnings: warned,
    };
    (answer, warnings)
}

#[cfg(test)]
#[path = "check.test.rs"]
mod tests;
