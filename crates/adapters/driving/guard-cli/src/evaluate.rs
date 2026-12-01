//! `ltk evaluate`: the hook. The payload the host sent is decided as `check`
//! decides a command or a file edit, and answered in the host's protocol:
//! what its adapter writes to each stream, and its exit code. Every failure
//! to decide is a denial there, never an error exit, which a host reads as
//! an allow; the one refusal is an `--engine` this binary has no adapter
//! for, said as every refusal is.

use std::io::Write;

use guard_application::{evaluate_hook, HookCall};
use presentation::{Catalog, Format};

use crate::config::{chosen, refuse, CatalogWords, DECLINED};
use crate::{CliError, Context, Stdout, Wiring};

/// What `evaluate` was asked, as the command line gave it.
pub(crate) struct Args {
    pub config: Option<String>,
    pub shell: Option<String>,
    pub engine: String,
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
    let Some(adapter) = wiring
        .hooks
        .iter()
        .find(|adapter| adapter.name() == args.engine)
    else {
        // Not a format to be refused over: the refusal is said in the one
        // the caller would have chosen, or the default.
        let tty = context.stdout == Stdout::Terminal;
        let format = chosen(asked, tty).unwrap_or_else(|_| Format::choose(false, None, tty));
        let known = wiring
            .hooks
            .iter()
            .map(|adapter| adapter.name())
            .collect::<Vec<_>>()
            .join(", ");
        let why = CliError::UnknownHookEngine {
            engine: args.engine,
            known,
        };
        return refuse(&why, DECLINED, format, context, catalog, err);
    };
    // An input that cannot be read is a payload that cannot be decoded: a
    // denial, in the host's own words.
    let input = wiring.input.read().unwrap_or_default();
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
    let call = HookCall {
        config: args.config.as_deref(),
        shell: args.shell.as_deref(),
    };
    let output = evaluate_hook(*adapter, &input, call, &wired);
    // The exit is the decision. A stream that cannot be written changes
    // nothing of it: a host reads any other exit as an allow.
    let _ = out.write_all(&output.stdout);
    let _ = err.write_all(&output.stderr);
    output.exit
}

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod tests;
