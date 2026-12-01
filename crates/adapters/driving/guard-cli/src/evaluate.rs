//! `ltk evaluate`: the hook. Go ltk's command: a payload on stdin, the
//! decision on stdout (a deny in the engine's wire, an allow nothing), notes
//! on stderr, exit 0 in every decision path (a host reads any other exit as
//! an allow, so a failing hook would disable the guard).
//!
//! The streams are not equals: stdout carries the DECISION, and if it cannot
//! be delivered the host never sees the deny, so that failure is said and
//! exits 1; stderr carries only a diagnostic, and the one channel a failed
//! diagnostic write could be reported on is stderr itself, so it is never
//! an error, whatever it would turn the exit into.

use std::io::Write;

use guard_application::{Hook, HookRequest};
use guard_ports::config::Words;
use guard_ports::{Change, Clock, ConfirmStore, ConfirmStores};
use presentation::Catalog;

use crate::config::CatalogWords;
use crate::{report, CliError, Context, Wiring};

/// The engine `--engine` defaults to.
pub(crate) const DEFAULT_ENGINE: &str = "claude-code";

/// What the hook's payload is read from (stdin, in the binary).
pub trait Input {
    /// All of it, or why it could not be read.
    fn read_all(&self) -> Result<Vec<u8>, String>;
}

/// What `evaluate` was asked, as the command line gave it.
pub(crate) struct Args {
    pub config: Option<String>,
    pub shell: Option<String>,
    pub engine: String,
    pub upgrade: bool,
}

pub(crate) fn run(
    args: Args,
    context: &Context,
    catalog: &Catalog,
    wiring: &Wiring<'_>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let words = CatalogWords(catalog);
    let hook = Hook {
        engines: wiring.engines,
        rules: wiring.rules,
        submodules: wiring.submodules,
        frontends: wiring.frontends,
        wrappers: wiring.wrappers,
        environment: wiring.environment,
        words: &words as &dyn Words,
        stores: wiring.stores,
        clock: wiring.clock,
        program: context.program,
    };
    let output = hook.evaluate(HookRequest {
        engine: &args.engine,
        config: args.config.as_deref().filter(|c| !c.is_empty()),
        shell: args.shell.as_deref(),
        upgrade: args.upgrade,
        payload: wiring.input.read_all(),
    });
    if !output.stdout.is_empty() {
        // Flushed, so a decision a buffer swallowed (a reader that has gone)
        // is an error here, not lost when the process ends.
        if let Err(e) = out.write_all(&output.stdout).and_then(|()| out.flush()) {
            let error = CliError::DecisionNotWritten {
                detail: e.to_string(),
            };
            return report(&error, None, context, catalog, err);
        }
    }
    // A lost diagnostic is never an error.
    let _ = err.write_all(&output.stderr);
    0
}

/// What a wiring that decides nothing holds: no overrides kept, a clock at
/// zero, an empty payload.
pub(crate) struct Nothing;

impl ConfirmStores for Nothing {
    fn at(&self, _state_path: &str) -> Box<dyn ConfirmStore + '_> {
        Box::new(Nothing)
    }
}

impl ConfirmStore for Nothing {
    fn transact(
        &self,
        _key: &str,
        _now: i64,
        step: &mut dyn FnMut(Option<confirm_policy::Band>) -> Change,
    ) -> Vec<Box<dyn coded_diagnostic::Diagnostic>> {
        step(None);
        Vec::new()
    }
}

impl Clock for Nothing {
    fn now(&self) -> i64 {
        0
    }
}

impl Input for Nothing {
    fn read_all(&self) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }
}
