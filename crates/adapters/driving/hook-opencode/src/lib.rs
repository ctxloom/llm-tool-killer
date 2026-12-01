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
//!   cannot be checked: it is [`Request::ungated`], which `evaluate`
//!   denies rather than let through unchecked.
//! - **The answer:** a clean allow is exit 0 and nothing said. A denial is
//!   exit 2 with the reason (and what to use instead) on stderr and nothing
//!   on stdout. Notes (an allow reached without analyzing the command, a
//!   confirm-by-repeat repeat) are said on stderr by `evaluate`, as every
//!   engine's are, and the plugin reads them as the allow they are.

mod error;

use coded_diagnostic::Diagnostic;
use guard_ports::{Denied, HookEngine, Request};
use serde_json::Value;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Unreadable, EN_US};

/// The exit by which a hook before a tool blocks it.
pub const BLOCKS: u8 = 2;

/// opencode, as ctxloom's plugin runs a hook for it.
#[derive(Copy, Clone, Debug, Default)]
pub struct OpenCode;

impl HookEngine for OpenCode {
    fn name(&self) -> &str {
        "opencode"
    }

    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        let payload: Value = serde_json::from_slice(input).map_err(|e| {
            Box::new(Unreadable::NotJson {
                ext_err_txt: e.to_string(),
            }) as Box<dyn Diagnostic>
        })?;
        let Value::Object(call) = &payload else {
            return Err(Box::new(Unreadable::NotAnObject));
        };
        // Only the trigger before a tool can block one; a payload that says
        // it is another's is not for this hook.
        if let Some(event) = call.get("event").and_then(Value::as_str) {
            if event != "tool.before" {
                return Err(Box::new(Unreadable::NotBeforeATool {
                    event: event.to_string(),
                }));
            }
        }
        let tool = call
            .get("tool")
            .and_then(Value::as_str)
            .filter(|tool| !tool.is_empty())
            .ok_or_else(|| Box::new(Unreadable::NoTool) as Box<dyn Diagnostic>)?;
        let arg = |key: &str| {
            call.get("args")
                .and_then(|args| args.get(key))
                .and_then(Value::as_str)
        };
        let mut request = Request {
            tool_name: tool.to_string(),
            ..Request::default()
        };
        let read = match tool {
            "bash" => arg("command").map(|command| request.command = command.to_string()),
            "edit" | "write" | "multiedit" => arg("filePath")
                .or_else(|| arg("file_path"))
                .filter(|path| !path.is_empty())
                .map(|path| request.file_path = path.to_string()),
            "patch" | "apply_patch" => arg("patchText")
                .and_then(patched_file)
                .map(|path| request.file_path = path),
            _ => None,
        };
        request.ungated = read.is_none();
        Ok(request)
    }

    fn deny(&self, reason: &str) -> Denied {
        Denied {
            stderr: reason.as_bytes().to_vec(),
            exit: BLOCKS,
            ..Denied::default()
        }
    }
}

/// The one file a patch touches, from its `*** Add|Update|Delete File:`
/// lines; none when it touches none or several, which a single path cannot
/// stand for.
fn patched_file(patch: &str) -> Option<String> {
    const HEADERS: [&str; 3] = ["*** Add File: ", "*** Update File: ", "*** Delete File: "];
    let mut files = patch.lines().filter_map(|line| {
        HEADERS
            .iter()
            .find_map(|header| line.strip_prefix(header))
            .map(str::trim_end)
            .filter(|path| !path.is_empty())
    });
    let file = files.next()?;
    files.next().is_none().then(|| file.to_string())
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
