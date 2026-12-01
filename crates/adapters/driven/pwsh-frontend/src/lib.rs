//! The PowerShell frontend, by deferring to PowerShell's own parser: no
//! PowerShell grammar is written here. The command line is handed to the
//! interpreter as data, parsed (never executed) with
//! `[System.Management.Automation.Language.Parser]::ParseInput`, every
//! `CommandAst` found and its elements written out as JSON, which is mapped
//! back to the command graph (Go's `frontend/pwsh/pwsh.go`).
//!
//! PowerShell is assumed present whenever it is the shell being guarded.
//! When it is not, parsing is refused and the caller's `on_parse_error`
//! decides. Where the parser reports errors, what was salvaged is still
//! lowered, and the refusal says the line is not understood whole.

use command_graph::{Pipeline, Script, Shell, SimpleCommand};
use guard_ports::{Frontend, ParseFailure};
use serde::Deserialize;

mod error;
mod process;
mod script;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{PwshError, EN_US};
pub use process::{ProcessRunner, PARSE_TIMEOUT};
pub use script::PARSE_SCRIPT;

/// Runs the parse script over a command line and answers its JSON.
pub trait Runner: Send + Sync {
    fn run(&self, source: &str) -> Result<Vec<u8>, PwshError>;
}

/// Lowers PowerShell command lines to the command graph.
pub struct PwshFrontend<R: Runner> {
    runner: R,
}

impl<R: Runner> PwshFrontend<R> {
    pub fn new(runner: R) -> PwshFrontend<R> {
        PwshFrontend { runner }
    }
}

/// The parse script's answer.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    commands: Vec<Command>,
    #[serde(default, rename = "hasErrors")]
    has_errors: bool,
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
struct Command {
    #[serde(default)]
    argv: Vec<Element>,
}

/// One element of a command: `lit` (a string constant), `param` (a
/// parameter, written with its dash) or `dyn` (anything else, as written).
#[derive(Deserialize)]
struct Element {
    #[serde(rename = "k")]
    _kind: String,
    #[serde(rename = "v")]
    value: String,
}

impl<R: Runner> Frontend for PwshFrontend<R> {
    fn shells(&self) -> &[Shell] {
        &[Shell::Pwsh]
    }

    fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure> {
        let empty = || Script {
            shell,
            pipelines: Vec::new(),
        };
        let data = self.runner.run(source).map_err(|e| ParseFailure {
            salvaged: empty(),
            reason: Box::new(e),
        })?;
        lower(&data, shell)
    }
}

/// The parser's JSON mapped to the graph. Every `CommandAst` is a command;
/// the structure around them (pipelines, blocks, subexpressions) is
/// flattened, which is enough because rules are matched against every
/// command. Errors the parser reported make a refusal with what was
/// salvaged, so the policy decides: matching a partial tree as if it were
/// the whole command would let a mangled but runnable one slip past.
fn lower(data: &[u8], shell: Shell) -> Result<Script, ParseFailure> {
    let answer: Answer = serde_json::from_slice(data).map_err(|e| ParseFailure {
        salvaged: Script {
            shell,
            pipelines: Vec::new(),
        },
        reason: Box::new(PwshError::Undecodable {
            detail: e.to_string(),
        }),
    })?;
    let script = Script {
        shell,
        pipelines: answer
            .commands
            .into_iter()
            .map(|c| Pipeline {
                connector: Default::default(),
                commands: vec![SimpleCommand {
                    argv: c.argv.into_iter().map(|e| e.value).collect(),
                    ..SimpleCommand::default()
                }],
            })
            .collect(),
    };
    if answer.has_errors {
        let detail = answer.errors.join("; ");
        return Err(ParseFailure {
            salvaged: script,
            reason: Box::new(PwshError::ParseErrors {
                detail: if detail.is_empty() {
                    "unspecified parse error".to_string()
                } else {
                    detail
                },
            }),
        });
    }
    Ok(script)
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
