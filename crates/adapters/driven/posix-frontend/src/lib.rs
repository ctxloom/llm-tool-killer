//! The POSIX frontend (ltk-rs-port.plan.md §S3): sh, bash, zsh and mksh
//! command lines parsed by brush-parser (the 10-21 parser ruling) and
//! lowered to the command graph as Go ltk 0.7's shell frontend lowers
//! them (internal/ltk/frontend/shell), its words expanded as mvdan's
//! expander expands them, against the [`Environment`] of the process whose
//! command is guarded. Nothing is ever executed: a substitution's body is
//! captured as a nested script and expands to nothing.
//!
//! Parity with Go is the owner's ruling (2026-11-02, "parity with golang
//! version"), but for what the workspace's `fixtures/divergences.yaml`
//! lists under `lowering`:
//! - the three gaps Go has, closed (plan §0): a declaration's assignments
//!   (`export X=git; $X push`), a here-document body's substitutions, and
//!   arrays (`"${cmd[@]}"`);
//! - zsh and mksh parsed as bash (L4 (a)): their own syntax is a parse
//!   failure, which `on_parse_error` decides;
//! - what brush reads otherwise than mvdan, and the limits below.
//!
//! The three mitigations brush needs (plan §0):
//! 1. `( ( cmd ) )`, which brush reads as arithmetic (upstream #1526), is
//!    re-read as the two subshells it is, so `cmd` is never hidden;
//! 2. no nesting can exhaust the stack: expansions and compound commands
//!    are counted before brush recurses on them, the converter counts its
//!    own depth, and everything runs on a thread whose stack holds the
//!    deepest nesting accepted; past [`NESTING_LIMIT`] or
//!    [`EXPANSION_LIMIT`] a command line is refused, never an abort;
//! 3. zsh and mksh are parsed as bash (L4).
//!
//! Every value is capped at [`VALUE_LIMIT`], and shell patterns are
//! matched in linear time, so no expansion stalls the hook (L3).

use std::panic::{catch_unwind, AssertUnwindSafe};

use command_graph::{Script, Shell};
use guard_ports::{Environment, Frontend, ParseFailure};

mod arith;
mod braces;
mod convert;
mod error;
mod expand;
mod lower;
mod pattern;
mod scan;
mod syntax;
#[cfg(test)]
mod testing;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{ParseError, EN_US};

use convert::{Converter, Dialect, Refusal};
use lower::Lowerer;

/// The deepest nesting accepted: compound commands, subshells and
/// substitutions inside one another. Deeper is refused before it is
/// parsed.
pub const NESTING_LIMIT: usize = 128;

/// The most expansions (`$(`, `$((`, `$[`, `${`) one command line may
/// hold, side by side or nested: brush's tokenizer recurses on each one
/// inside another, so they are counted before it runs.
pub const EXPANSION_LIMIT: usize = 1024;

/// The longest any expanded value may grow, in bytes: past it the word
/// takes Go's literal fallback.
pub const VALUE_LIMIT: usize = 1 << 20;

/// The stack the parse and the lowering run on: it holds the deepest
/// nesting the limits accept, with room to spare.
const STACK_SIZE: usize = 256 << 20;

/// The POSIX shells' frontend, expanding words against `E`.
pub struct PosixFrontend<E> {
    env: E,
}

impl<E: Environment> PosixFrontend<E> {
    pub fn new(env: E) -> PosixFrontend<E> {
        PosixFrontend { env }
    }
}

/// The dialects this frontend parses, in Go's order.
const SHELLS: [Shell; 4] = [Shell::Sh, Shell::Bash, Shell::Zsh, Shell::Mksh];

impl<E: Environment> Frontend for PosixFrontend<E> {
    fn shells(&self) -> &[Shell] {
        &SHELLS
    }

    fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure> {
        let refuse = |reason: ParseError| ParseFailure {
            salvaged: Script {
                shell,
                pipelines: Vec::new(),
            },
            reason: Box::new(reason),
        };
        // mvdan's reader: a NUL is ignored, `\r\n` is a newline.
        let src = source.replace("\r\n", "\n").replace('\0', "");
        if scan::expansions(&src) > EXPANSION_LIMIT {
            return Err(refuse(ParseError::TooManyExpansions {
                shell,
                limit: EXPANSION_LIMIT,
            }));
        }
        let env: &dyn Environment = &self.env;
        let outcome = std::thread::scope(|scope| {
            std::thread::Builder::new()
                .stack_size(STACK_SIZE)
                .spawn_scoped(scope, || {
                    catch_unwind(AssertUnwindSafe(|| lower(shell, &src, env)))
                })
                .map(|thread| thread.join())
        });
        let fault = |detail: String| Err(refuse(ParseError::Internal { shell, detail }));
        match outcome {
            Ok(Ok(Ok(Ok(script)))) => Ok(script),
            Ok(Ok(Ok(Err(Refusal::Syntax(detail))))) => {
                Err(refuse(ParseError::Syntax { shell, detail }))
            }
            Ok(Ok(Ok(Err(Refusal::TooDeep)))) => Err(refuse(ParseError::TooDeep {
                shell,
                limit: NESTING_LIMIT,
            })),
            Ok(Ok(Err(panic)) | Err(panic)) => fault(panic_text(panic.as_ref())),
            Err(spawn) => fault(spawn.to_string()),
        }
    }
}

/// `src` parsed and lowered as `shell`; zsh and mksh as bash (L4).
fn lower(shell: Shell, src: &str, env: &dyn Environment) -> Result<Script, Refusal> {
    let dialect = if shell == Shell::Sh {
        Dialect::Posix
    } else {
        Dialect::Bash
    };
    let stmts = Converter::new(dialect).program(src, 0)?;
    let pipelines = Lowerer::new(shell, env).lower_stmts(&stmts);
    Ok(Script { shell, pipelines })
}

/// What a panic said, as Go's `%v` of a recovered value.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "oracle.test.rs"]
mod oracle;
#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
