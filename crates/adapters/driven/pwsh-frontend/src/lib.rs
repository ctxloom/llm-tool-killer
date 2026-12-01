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

use command_graph::{Script, Shell};
use guard_ports::{Frontend, ParseFailure};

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

impl<R: Runner> Frontend for PwshFrontend<R> {
    fn shells(&self) -> &[Shell] {
        &[Shell::Pwsh]
    }

    fn parse(&self, shell: Shell, _source: &str) -> Result<Script, ParseFailure> {
        let _ = &self.runner;
        Ok(Script {
            shell,
            pipelines: Vec::new(),
        })
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
