//! `manage install` and `manage uninstall`, as the command line runs them:
//! each notice the use case reports is said on stderr after the program's
//! name, and what a dry run would write is the answer on stdout.

use std::io::Write;

use crate::companion::Format;
use guard_application::{Action, Notice, Request, Services};
use presentation::Catalog;

use crate::{output_failed, CliError, Context};

/// The use case `action` over `request`.
pub(crate) fn run(
    action: Action,
    request: &Request,
    services: &Services<'_>,
    context: &Context,
    catalog: &Catalog,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), CliError> {
    // A stderr that cannot be written never changes the exit.
    let mut said = |notice: Notice| {
        let _ = writeln!(err, "{}: {}", context.program, catalog.message(&notice));
    };
    match action(services, request, &mut said)? {
        Some(settings) => out.write_all(&settings).map_err(output_failed),
        None => Ok(()),
    }
}

/// `manage status` in `format`: JSON, or a line for each file.
pub(crate) fn status(
    services: &Services<'_>,
    catalog: &Catalog,
    format: Format,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let answer = guard_application::status(services, &|why| catalog.message(why));
    match format {
        Format::Json => presentation::write_json(out, &answer),
        _ => out.write_all(text_of(&answer).as_bytes()),
    }
    .map_err(output_failed)
}

/// A line for each file: where, and what it holds for ltk's hook.
fn text_of(answer: &guard_application::Status) -> String {
    let mut text = String::new();
    for engine in &answer.engines {
        let scope = match engine.scope {
            guard_application::FileScope::Project => "project",
            guard_application::FileScope::User => "user",
        };
        let said = match (&engine.error, &engine.command) {
            (Some(error), _) => format!("cannot be read: {error}"),
            (None, None) => "no hook".to_string(),
            (None, Some(command)) => format!(
                "{command} ({}matcher, written by {})",
                if engine.matcher_current == Some(true) {
                    "current "
                } else {
                    "STALE "
                },
                engine.source.unwrap_or("other")
            ),
        };
        text.push_str(&format!(
            "{} {scope} {}: {said}\n",
            engine.engine, engine.file
        ));
    }
    if text.is_empty() {
        text.push_str("no engine\n");
    }
    text
}
