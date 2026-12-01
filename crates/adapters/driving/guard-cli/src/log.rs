//! `ltk log`: the denials the denial log holds, read back. JSON (the default
//! off a terminal) is the committed schema's answer; text is a line each.

use std::io::Write;

use guard_application::Refused;
use guard_ports::config::Unloaded;
use presentation::{Catalog, Format};

use crate::config::{chosen, refuse, DECLINED, FAILED};
use crate::{CliError, Context, Stdout, Wiring};

/// What `log` was asked, as the command line gave it.
pub(crate) struct Args {
    pub since: Option<String>,
    pub config: Option<String>,
}

pub(crate) fn run(
    args: Args,
    asked: Option<&str>,
    context: &Context,
    catalog: &Catalog,
    wiring: &Wiring<'_>,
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
    // The log is where the config's state is: the config is found, not read
    // for its rules, so a config with problems does not hide its log.
    let config_path = match wiring.rules.load(args.config.as_deref(), false) {
        Ok(loaded) => loaded.path,
        Err(Unloaded::Failed(why)) => return refuse(&*why, FAILED, format, context, catalog, err),
        Err(Unloaded::Declined(why)) => {
            return refuse(&*why, DECLINED, format, context, catalog, err)
        }
    };
    match guard_application::read_log(
        wiring.denials,
        config_path.as_deref(),
        args.since.as_deref(),
    ) {
        Ok(answer) => {
            let written = match format {
                Format::Json => presentation::write_json(out, &answer),
                _ => out.write_all(text_of(&answer).as_bytes()),
            };
            match written {
                Ok(()) => 0,
                Err(e) => {
                    let error = CliError::Output {
                        detail: e.to_string(),
                    };
                    refuse(&error, FAILED, format, context, catalog, err)
                }
            }
        }
        Err(Refused::Failed(why)) => refuse(&*why, FAILED, format, context, catalog, err),
        Err(Refused::Declined(why)) => refuse(&*why, DECLINED, format, context, catalog, err),
    }
}

/// A line for each denial: when, the rule (`-` when none), the kind, the
/// dialect (`-` when none), and the command.
fn text_of(answer: &guard_application::LogAnswer) -> String {
    answer
        .denials
        .iter()
        .map(|d| {
            format!(
                "{} {} {} {}: {}\n",
                d.time,
                d.rule_id.as_deref().unwrap_or("-"),
                d.kind,
                d.shell.as_deref().unwrap_or("-"),
                d.command
            )
        })
        .collect()
}

#[cfg(test)]
#[path = "log.test.rs"]
mod tests;
