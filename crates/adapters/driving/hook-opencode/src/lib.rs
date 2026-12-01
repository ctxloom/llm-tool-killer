//! The opencode hook, for ctxloom's opencode plugin: the hooks a bundle
//! authors run by a shell with the call on stdin, `{event, tool, session,
//! call, args}` (`event` is `tool.before`), and a hook that exits 2 blocks
//! the call, saying on stderr why; any other exit lets it through.
//!
//! - **Gated tools:** `bash` (its `args.command`), `edit`, `write` and
//!   `multiedit` (their `args.filePath`) and `patch` or `apply_patch` (the
//!   one file their `args.patchText` touches): the tools ctxloom's plugin
//!   narrows a file-edit or a shell hook to. A call to another tool, or to
//!   one of these with no readable target, reached the hook all the same and
//!   cannot be checked: it is [`HookTarget::Ungated`], which `evaluate`
//!   denies rather than let through unchecked.
//! - **The answer:** a clean allow is exit 0 and nothing said. A denial is
//!   exit 2 with the reason (and what to use instead) on stderr and nothing
//!   on stdout. An allow reached without analyzing the command says so on
//!   stderr, as every engine's does, and the plugin reads it as the allow
//!   it is.

mod error;

use coded_diagnostic::Diagnostic;
use guard_ports::{HookAdapter, HookOutput, HookRequest, HookResponse};

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Unreadable, EN_US};

/// The exit by which a hook before a tool blocks it.
pub const BLOCKS: u8 = 2;

/// opencode, as ctxloom's plugin runs a hook for it.
#[derive(Copy, Clone, Debug, Default)]
pub struct OpenCode;

impl HookAdapter for OpenCode {
    fn name(&self) -> &'static str {
        "opencode"
    }

    fn decode(&self, _input: &[u8]) -> Result<HookRequest, Box<dyn Diagnostic>> {
        todo!()
    }

    fn encode(&self, _response: &HookResponse) -> HookOutput {
        todo!()
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
