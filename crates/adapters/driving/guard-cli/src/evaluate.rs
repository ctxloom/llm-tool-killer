//! `ltk evaluate`: the hook. The payload the host sent is decided as `check`
//! decides a command or a file edit, and answered in the host's protocol:
//! what its adapter writes to each stream, and its exit code. Every failure
//! to decide is a denial there, never an error exit, which a host reads as
//! an allow; the one refusal is an `--engine` this binary has no adapter
//! for, said as every refusal is.

use std::io::Write;

use presentation::Catalog;

use crate::Context;
use crate::Wiring;

/// What `evaluate` was asked, as the command line gave it.
pub(crate) struct Args {
    pub config: Option<String>,
    pub shell: Option<String>,
    pub engine: String,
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
    let _ = (args.config, args.shell, args.engine);
    todo!()
}

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod tests;
