//! `ltk lock`, `ltk unlock` and `ltk locks check`: the test lock's verbs.
//! JSON (the default off a terminal) is `format: 1` and what was done; text
//! is a line each.

use std::io::Write;

use coded_diagnostic::{Arg, Diagnostic};
use guard_application::{LockRequest, Refused};
use presentation::{Catalog, Format};
use serde_json::{json, Value};
use test_locks::Finding;

use crate::config::{chosen, refuse, DECLINED, FAILED};
use crate::{CliError, Context, Stdout, Wiring};

/// What the verb does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Verb {
    Lock {
        paths: Vec<String>,
        commit: Option<String>,
    },
    Unlock {
        paths: Vec<String>,
    },
    Check,
}

/// What a lock verb was asked, as the command line gave it.
pub(crate) struct Args {
    pub verb: Verb,
    pub config: Option<String>,
}

impl Args {
    /// The verb and config of a lock command.
    ///
    /// # Panics
    /// `command` is no lock command: the caller dispatches on that.
    pub(crate) fn of(command: crate::Command) -> Args {
        use crate::Command;
        match command {
            Command::Lock {
                paths,
                commit,
                config,
            } => Args {
                verb: Verb::Lock { paths, commit },
                config,
            },
            Command::Unlock { paths, config } => Args {
                verb: Verb::Unlock { paths },
                config,
            },
            Command::LocksCheck { config } => Args {
                verb: Verb::Check,
                config,
            },
            _ => unreachable!("only the lock commands are handed here"),
        }
    }
}

/// What a verb answers: the JSON document, the text, and the exit.
struct Answer {
    json: Value,
    text: String,
    exit: u8,
}

/// The path a finding is about; empty when it is about none.
fn path_of(finding: &Finding) -> String {
    finding
        .args()
        .into_iter()
        .find_map(|(name, arg)| match (name, arg) {
            ("path", Arg::Str(path)) => Some(path),
            _ => None,
        })
        .unwrap_or_default()
}

fn findings(catalog: &Catalog, found: &[Finding]) -> Vec<Value> {
    found
        .iter()
        .map(|f| json!({"code": f.code(), "path": path_of(f), "message": catalog.message(f)}))
        .collect()
}

fn lines(catalog: &Catalog, prefix: &str, found: &[Finding]) -> String {
    found
        .iter()
        .map(|f| format!("{prefix}{}\n", catalog.message(f)))
        .collect()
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
    let config = args.config.as_deref();
    let done = match &args.verb {
        Verb::Lock { paths, commit } => guard_application::lock(
            wiring.locks,
            wiring.rules,
            LockRequest {
                paths,
                commit: commit.as_deref(),
                config,
            },
        )
        .map(|done| locked_answer(catalog, &done)),
        Verb::Unlock { paths } => {
            guard_application::unlock(wiring.locks, wiring.rules, paths, config).map(|paths| {
                Answer {
                    json: json!({"format": guard_application::FORMAT, "unlocked": paths}),
                    text: paths.iter().map(|p| format!("unlocked {p}\n")).collect(),
                    exit: 0,
                }
            })
        }
        Verb::Check => guard_application::check_locks(wiring.locks, wiring.rules, config)
            .map(|checked| checked_answer(catalog, &checked)),
    };
    match done {
        Ok(answer) => {
            let written = match format {
                Format::Json => presentation::write_json(out, &answer.json),
                _ => out.write_all(answer.text.as_bytes()),
            };
            match written {
                Ok(()) => answer.exit,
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

fn locked_answer(catalog: &Catalog, done: &guard_application::Locked) -> Answer {
    let locked: Vec<Value> = done
        .locked
        .iter()
        .map(|e| json!({"path": e.path, "hash": e.hash, "commit": e.commit}))
        .collect();
    let mut text: String = done
        .locked
        .iter()
        .map(|e| format!("locked {}\n", e.path))
        .collect();
    text.push_str(&lines(catalog, "skipped ", &done.skipped));
    Answer {
        json: json!({
            "format": guard_application::FORMAT,
            "locked": locked,
            "skipped": findings(catalog, &done.skipped),
        }),
        text,
        exit: 0,
    }
}

fn checked_answer(catalog: &Catalog, checked: &guard_application::LocksChecked) -> Answer {
    let ok = checked.drift.is_empty();
    let text = if ok {
        format!("ok: {} locked files hold what was locked\n", checked.locks)
    } else {
        lines(catalog, "", &checked.drift)
    };
    Answer {
        json: json!({
            "format": guard_application::FORMAT,
            "ok": ok,
            "locks": checked.locks,
            "drift": findings(catalog, &checked.drift),
        }),
        text,
        exit: if ok { 0 } else { DECLINED },
    }
}
