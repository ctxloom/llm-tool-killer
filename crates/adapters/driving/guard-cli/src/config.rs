//! `config show` and `config validate`: the family's conventions, where the
//! rest of the surface keeps Go's. `--format` is `json` or `text` (json off
//! a terminal); a failure is the envelope `{code, args, message, fix?}` on
//! stderr in json, `<program>: <message>` and its `  fix:` line in text;
//! exit 0 on an answer, 48 when the state forbids one (a config that holds
//! problems has no rules to show, and `validate` of one exits 48 after its
//! answer), 32 when something broke (the config cannot be read).

use std::io::Write;

use coded_diagnostic::Diagnostic;
use guard_application::{Refused, Show, Validate};
use guard_ports::config::{ConfigSource, Found, Words};
use presentation::{Catalog, Format};

use crate::{CliError, Context, Stdout};

/// The failed exit: something broke.
pub(crate) const FAILED: u8 = 32;
/// The declined exit: the request or the state forbids it.
pub(crate) const DECLINED: u8 = 48;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum Verb {
    Show,
    Validate,
}

/// Nothing: no config is found, there are no submodules, the environment is
/// empty.
pub(crate) struct NoConfig;

impl guard_ports::config::RulesSource for NoConfig {
    fn load(
        &self,
        _explicit: Option<&str>,
        _upgrade: bool,
    ) -> Result<guard_ports::config::Loaded, guard_ports::config::Unloaded> {
        Ok(guard_ports::config::Loaded {
            path: None,
            config: command_rules::Config::empty(),
            generation: None,
            upgraded: None,
            note: None,
        })
    }
}

impl guard_ports::config::Submodules for NoConfig {
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        Ok(Vec::new())
    }
}

impl guard_ports::Environment for NoConfig {
    fn var(&self, _name: &str) -> Option<String> {
        None
    }

    fn home_of(&self, _user: &str) -> Option<String> {
        None
    }
}

impl crate::Schemas for NoConfig {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        std::ops::RangeInclusive::new(1, 0)
    }

    fn render(&self, _generation: u32) -> Option<String> {
        None
    }
}

impl ConfigSource for NoConfig {
    fn inspect(
        &self,
        _explicit: Option<&str>,
        _upgrade: bool,
    ) -> Result<Option<Found>, Box<dyn Diagnostic>> {
        Ok(None)
    }
}

/// The catalog's words.
pub(crate) struct CatalogWords<'a>(pub(crate) &'a Catalog);

impl Words for CatalogWords<'_> {
    fn message(&self, diagnostic: &dyn Diagnostic) -> String {
        self.0.message(diagnostic)
    }

    fn fix(&self, diagnostic: &dyn Diagnostic) -> Option<String> {
        self.0.fix(diagnostic)
    }
}

/// Run `verb`; the exit code.
pub(crate) fn run(
    (verb, upgrade, config): (Verb, bool, Option<&str>),
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    source: &dyn ConfigSource,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let tty = context.stdout == Stdout::Terminal;
    let format = match chosen(asked, tty) {
        Ok(format) => format,
        Err(error) => {
            let seen = Format::choose(false, None, tty);
            return refuse(&error, DECLINED, seen, context, catalog, err);
        }
    };
    let result = match verb {
        Verb::Show => guard_application::show(source, config, upgrade)
            .map(|answer| (Answered::Show(answer), 0)),
        Verb::Validate => {
            guard_application::validate(source, &CatalogWords(catalog), config, upgrade).map(
                |answer| {
                    let code = if answer.valid { 0 } else { DECLINED };
                    (Answered::Validate(answer), code)
                },
            )
        }
    };
    match result {
        Ok((answer, code)) => match answer.write(format, out) {
            Ok(()) => code,
            Err(e) => {
                let error = CliError::Output {
                    detail: e.to_string(),
                };
                refuse(&error, FAILED, format, context, catalog, err)
            }
        },
        Err(Refused::Failed(why)) => refuse(&*why, FAILED, format, context, catalog, err),
        Err(Refused::Declined(why)) => refuse(&*why, DECLINED, format, context, catalog, err),
    }
}

/// `config schema`: the JSON Schema of a generation, printed as it is in
/// either format; a generation that is no number or has no schema is a
/// refusal (exit 48) in the family's envelope.
pub(crate) fn schema(
    (schemas, source): (&dyn crate::Schemas, &dyn ConfigSource),
    (asked_generation, config): (Option<&str>, Option<&str>),
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let tty = context.stdout == Stdout::Terminal;
    let format = match chosen(asked, tty) {
        Ok(format) => format,
        Err(error) => {
            let seen = Format::choose(false, None, tty);
            return refuse(&error, DECLINED, seen, context, catalog, err);
        }
    };
    // `--config FILE` without a generation asked: the generation the file
    // was written as.
    let written = match (asked_generation, config) {
        (None, Some(config)) => match source.inspect(Some(config), false) {
            Ok(found) => found
                .and_then(|found| found.inspected.generation)
                .map(|generation| generation.found.to_string()),
            Err(why) => return refuse(&*why, FAILED, format, context, catalog, err),
        },
        _ => None,
    };
    match crate::schema::print(schemas, asked_generation.or(written.as_deref()), out) {
        Ok(()) => 0,
        Err(error @ CliError::Output { .. }) => {
            refuse(&error, FAILED, format, context, catalog, err)
        }
        Err(error) => refuse(&error, DECLINED, format, context, catalog, err),
    }
}

/// `asked` as a format: text or json; none (or empty) is text on a
/// terminal and json off one.
pub(crate) fn chosen(asked: Option<&str>, tty: bool) -> Result<Format, CliError> {
    let asked = match asked {
        None | Some("") => None,
        Some("json") => Some(Format::Json),
        Some("text") => Some(Format::Text),
        Some(other) => {
            return Err(CliError::ConfigFormat {
                value: other.to_string(),
            })
        }
    };
    Ok(Format::choose(false, asked, tty))
}

enum Answered {
    Show(Show),
    Validate(Validate),
}

impl Answered {
    fn write(&self, format: Format, out: &mut dyn Write) -> std::io::Result<()> {
        match (format, self) {
            (Format::Json, Answered::Show(answer)) => presentation::write_json(out, answer),
            (Format::Json, Answered::Validate(answer)) => presentation::write_json(out, answer),
            (_, Answered::Show(answer)) => out.write_all(show_text(answer).as_bytes()),
            (_, Answered::Validate(answer)) => out.write_all(validate_text(answer).as_bytes()),
        }
    }
}

fn show_text(show: &Show) -> String {
    let (Some(path), Some(defaults), Some(rules), Some(path_rules)) = (
        &show.config_path,
        &show.defaults,
        &show.rules,
        &show.path_rules,
    ) else {
        return "no rules config found; nothing is being gated\n".to_string();
    };
    let stamp = match show.schema_version {
        Some(Some(n)) => format!("schema_version {n}"),
        _ => "unstamped".to_string(),
    };
    let mut text = format!("config: {path} ({stamp})\n");
    text.push_str(&format!(
        "defaults: shell={} on_parse_error={} repeat_window_seconds={} repeat_delay_seconds={}\n",
        defaults.shell.unwrap_or("-"),
        defaults.on_parse_error,
        defaults.repeat_window_seconds,
        defaults.repeat_delay_seconds,
    ));
    for (title, list) in [("rules", rules), ("path_rules", path_rules)] {
        text.push_str(&format!("{title} ({}):\n", list.len()));
        for rule in list {
            let lines = rule.span.as_ref().map_or(String::new(), |s| {
                format!("  lines {}-{}", s.start_line, s.end_line)
            });
            text.push_str(&format!(
                "  [{}] {}  {} {}{lines}\n",
                rule.index, rule.id, rule.action, rule.mode
            ));
        }
    }
    text
}

fn validate_text(validate: &Validate) -> String {
    let Some(path) = &validate.config_path else {
        return "no rules config found; nothing is being gated\n".to_string();
    };
    if validate.valid {
        return format!("{path}: valid\n");
    }
    let mut text = String::new();
    for problem in &validate.problems {
        text.push_str(&format!(
            "{path}:{}:{}: {}: {}\n",
            problem.line, problem.column, problem.code, problem.message
        ));
        if let Some(fix) = &problem.fix {
            text.push_str(&format!("  fix: {fix}\n"));
        }
    }
    text.push_str(&format!("{} problem(s)\n", validate.problems.len()));
    text
}

/// Say `why` on stderr, in the envelope when `format` is json, and return
/// `code`.
pub(crate) fn refuse(
    why: &dyn Diagnostic,
    code: u8,
    format: Format,
    context: &Context,
    catalog: &Catalog,
    err: &mut dyn Write,
) -> u8 {
    let fix = catalog.fix(why);
    let _ = match format {
        Format::Json => {
            let mut envelope =
                serde_json::to_value(catalog.envelope(why)).unwrap_or(serde_json::Value::Null);
            if let (Some(fix), Some(object)) = (&fix, envelope.as_object_mut()) {
                object.insert("fix".to_string(), serde_json::Value::String(fix.clone()));
            }
            presentation::write_json(err, &envelope)
        }
        _ => {
            let mut text = format!("{}: {}\n", context.program, catalog.message(why));
            if let Some(fix) = fix {
                text.push_str(&format!("  fix: {fix}\n"));
            }
            err.write_all(text.as_bytes())
        }
    };
    code
}

#[cfg(test)]
#[path = "config.test.rs"]
mod tests;
