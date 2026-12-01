//! `ltk check`: would this command (or file edit) be blocked? Go ltk's
//! command, with the family's conventions: the answer on stdout in json or
//! text, a deny answered with exit 0, notes and warnings on stderr, a
//! refusal as the envelope (exit 48; 32 when something broke).

use std::io::Write;

use guard_application::{Check, CheckRequest, Checked, Refused, Target};
use presentation::{Catalog, Format};

use crate::config::{chosen, refuse, CatalogWords, DECLINED, FAILED};
use crate::{CliError, Context, Stdout, Wiring};

/// What `check` was asked, as the command line gave it.
pub(crate) struct Args {
    pub command: Option<String>,
    pub path: Option<String>,
    pub config: Option<String>,
    pub shell: Option<String>,
    pub write_upgrades: bool,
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
    let target = match (&args.command, &args.path) {
        (Some(command), None) => Target::Command(command),
        (None, Some(path)) => Target::Path(path),
        (None, None) => {
            return refuse(
                &CliError::CheckNeedsTarget,
                DECLINED,
                format,
                context,
                catalog,
                err,
            )
        }
        (Some(_), Some(_)) => {
            return refuse(
                &CliError::CheckTargets,
                DECLINED,
                format,
                context,
                catalog,
                err,
            )
        }
    };
    let words = CatalogWords(catalog);
    let wired = guard_application::Wiring {
        rules: wiring.rules,
        submodules: wiring.submodules,
        frontends: wiring.frontends,
        wrappers: wiring.wrappers,
        environment: wiring.environment,
        words: &words,
        denials: Some(guard_application::Denials {
            log: wiring.denials,
            clock: wiring.clock,
        }),
    };
    let request = CheckRequest {
        target,
        config: args.config.as_deref(),
        shell: args.shell.as_deref(),
        upgrade: args.write_upgrades,
    };
    match guard_application::check(request, &wired) {
        Ok(Checked {
            answer,
            note,
            warnings,
        }) => {
            if let Some(note) = note {
                let _ = writeln!(err, "{}: {}", context.program, catalog.message(&*note));
            }
            for warning in &warnings {
                let _ = writeln!(
                    err,
                    "{}: warning: {}",
                    context.program,
                    catalog.message(&**warning)
                );
            }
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

/// The verdict as a person reads it, as Go prints it.
fn text_of(answer: &Check) -> String {
    if answer.decision == "allow" {
        return if answer.analyzed {
            "allow\n".to_string()
        } else {
            format!(
                "allow\nnote: could not fully analyze this command ({}); allowed per \
                 defaults.on_parse_error\n",
                answer.parse_error
            )
        };
    }
    let mut text = "deny\n".to_string();
    if !answer.message.is_empty() {
        text.push_str(&format!("{}\n", answer.message));
    }
    if !answer.suggestion.is_empty() {
        text.push_str(&format!("Use instead: {}\n", answer.suggestion));
    }
    text
}
