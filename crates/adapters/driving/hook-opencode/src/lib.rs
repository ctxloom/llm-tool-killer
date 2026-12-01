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
use guard_ports::{HookAdapter, HookOutput, HookRequest, HookResponse, HookTarget};
use serde_json::Value;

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

    fn decode(&self, input: &[u8]) -> Result<HookRequest, Box<dyn Diagnostic>> {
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
        let target = match tool {
            "bash" => arg("command").map(|command| HookTarget::Command(command.to_string())),
            "edit" | "write" | "multiedit" => arg("filePath")
                .or_else(|| arg("file_path"))
                .filter(|path| !path.is_empty())
                .map(|path| HookTarget::Path(path.to_string())),
            "patch" | "apply_patch" => arg("patchText")
                .and_then(patched_file)
                .map(HookTarget::Path),
            _ => None,
        };
        Ok(HookRequest {
            tool: tool.to_string(),
            target: target.unwrap_or(HookTarget::Ungated),
            shell: None,
        })
    }

    fn encode(&self, response: &HookResponse) -> HookOutput {
        if response.allow {
            return HookOutput {
                stderr: if response.unanalyzed {
                    response.unanalyzed_note().into_bytes()
                } else {
                    Vec::new()
                },
                ..HookOutput::default()
            };
        }
        HookOutput {
            stderr: response.message().into_bytes(),
            exit: BLOCKS,
            ..HookOutput::default()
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
