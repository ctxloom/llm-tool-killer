//! `ltk log`: the denials the denial log holds, read back. JSON (the default
//! off a terminal) is the committed schema's answer; text is a line each.

use std::io::Write;

use presentation::Catalog;

use crate::{Context, Wiring};

/// What `log` was asked, as the command line gave it.
pub(crate) struct Args {
    pub since: Option<String>,
    pub config: Option<String>,
}

pub(crate) fn run(
    args: Args,
    _asked: Option<&str>,
    _context: &Context,
    _catalog: &Catalog,
    _wiring: &Wiring<'_>,
    _out: &mut dyn Write,
    _err: &mut dyn Write,
) -> u8 {
    let _ = (args.since, args.config);
    todo!()
}

#[cfg(test)]
#[path = "log.test.rs"]
mod tests;
