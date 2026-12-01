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
    _services: &Services<'_>,
    _format: Format,
    _out: &mut dyn Write,
) -> Result<(), CliError> {
    todo!()
}
