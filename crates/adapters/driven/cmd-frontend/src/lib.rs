//! The cmd frontend: a hand-written lexer and parser for Windows cmd.exe
//! command lines, as no AST parser exists for them (Go's
//! `frontend/cmd/cmd.go`).
//!
//! It covers the grammar that matters for rule matching: the operators
//! `&`, `&&`, `||` and `|`, `( ... )` groups (flattened), `"..."` quoting,
//! `^` escapes, `%VAR%` (kept literally: cmd's value resolution is out of
//! scope) and redirections (kept off argv). Control-flow keywords are
//! surfaced as ordinary command words, which names the programs that run.
//!
//! It is best effort: whatever it recovers is always returned, and the one
//! thing it refuses is tokens left over after a whole parse, which means an
//! unmatched `)` at the top (everything after it would otherwise vanish
//! from the graph while cmd.exe still runs it).

use command_graph::{Script, Shell};
use guard_ports::{Frontend, ParseFailure};

mod error;
mod lex;
mod parse;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{UnexpectedToken, EN_US};

/// Lowers cmd.exe command lines to the command graph.
#[derive(Clone, Copy, Debug, Default)]
pub struct CmdFrontend;

impl CmdFrontend {
    pub fn new() -> CmdFrontend {
        CmdFrontend
    }
}

impl Frontend for CmdFrontend {
    fn shells(&self) -> &[Shell] {
        &[Shell::Cmd]
    }

    fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure> {
        let mut parser = parse::Parser::new(lex::lex(source));
        let pipelines = parser.parse();
        let script = Script { shell, pipelines };
        match parser.leftover() {
            None => Ok(script),
            Some(token) => Err(ParseFailure {
                salvaged: script,
                reason: Box::new(UnexpectedToken {
                    token: token.text(),
                }),
            }),
        }
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
