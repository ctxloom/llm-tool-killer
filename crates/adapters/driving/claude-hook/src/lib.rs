//! The claude-code hook wire (Go's `engine/claudecode.go` and the shared
//! `engines/claude/hooks_wire.go`): a PreToolUse payload on stdin, a deny
//! on stdout.
//!
//! - **Decode.** `tool_name` and `tool_input.{command, file_path,
//!   notebook_path}` are read the way Go's `encoding/json` reads them into
//!   its struct: a key matches its field in any case, a duplicate key
//!   overwrites, `null` leaves a field alone, an unknown key is ignored,
//!   and a field of the wrong type is an error. A notebook edit spells its
//!   target `notebook_path`, which stands where `file_path` is empty.
//!   `apply_patch`, opencode's tool on the same wire, is gated by the one
//!   file its patch touches.
//! - **Gated tools.** `Bash`, `PowerShell`, `Edit`, `Write`, `MultiEdit`
//!   and `NotebookEdit` ([`GATED_TOOLS`]), the one list both the installed
//!   matcher and this decode derive from. A tool the installed matcher
//!   fired on that is not in it is [`Request::ungated`].
//! - **Encode.** A deny is `{"hookSpecificOutput":{...}}` as
//!   `encoding/json` writes it (so `<`, `>`, `&`, U+2028 and U+2029 are
//!   `\u` escapes), on stdout, exit 0. An allow writes nothing.

use coded_diagnostic::Diagnostic;
use guard_ports::{HookEngine, Request};

mod error;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Undecodable, EN_US};

/// The engine's name, as `--engine` names it.
pub const ENGINE: &str = "claude-code";

/// The tools ltk knows how to read.
pub const GATED_TOOLS: [&str; 6] = [
    "Bash",
    "PowerShell",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
];

/// The PreToolUse matcher.
pub fn matcher() -> String {
    String::new()
}

/// The claude-code hook wire.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClaudeCode;

impl HookEngine for ClaudeCode {
    fn name(&self) -> &str {
        ENGINE
    }

    fn decode(&self, _input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        Ok(Request::default())
    }

    fn deny(&self, reason: &str) -> Vec<u8> {
        deny(reason).into_bytes()
    }
}

/// A deny with `reason`.
pub fn deny(_reason: &str) -> String {
    String::new()
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
