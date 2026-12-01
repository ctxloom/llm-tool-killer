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

use std::sync::OnceLock;

use coded_diagnostic::Diagnostic;
use command_graph::Shell;
use guard_ports::{Denied, HookEngine, Request};
use regex::Regex;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

mod error;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{Undecodable, EN_US};

/// The engine's name, as `--engine` names it.
pub const ENGINE: &str = "claude-code";

/// The tools ltk knows how to read: the shell-bound ones (command rules) and
/// the file-editing ones (path rules). The single source for both the
/// installed matcher and the runtime's recognition of a payload: two lists
/// over a vendor-owned, changing tool set is how one goes stale and
/// silently stops gating.
pub const GATED_TOOLS: [&str; 6] = [
    "Bash",
    "PowerShell",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
];

/// opencode's patch tool, which its bridge passes on this wire under its own
/// name and input. Never part of the matcher installed into claude.
const APPLY_PATCH: &str = "apply_patch";

/// The PreToolUse matcher: the gated tools joined by `|`.
pub fn matcher() -> String {
    GATED_TOOLS.join("|")
}

/// The claude-code hook wire.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClaudeCode;

impl HookEngine for ClaudeCode {
    fn name(&self) -> &str {
        ENGINE
    }

    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        decode(input).map_err(|detail| Box::new(Undecodable { detail }) as Box<dyn Diagnostic>)
    }

    fn deny(&self, reason: &str) -> Denied {
        Denied {
            stdout: deny(reason).into_bytes(),
            ..Denied::default()
        }
    }
}

/// A deny with `reason`, as Go's `json.Marshal` writes the decision: the
/// reason is left out when empty (it never is: a deny always says why).
pub fn deny(reason: &str) -> String {
    let mut out = String::from(
        "{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\"",
    );
    if !reason.is_empty() {
        out.push_str(",\"permissionDecisionReason\":");
        out.push_str(&go_text::json_string(reason));
    }
    out.push_str("}}");
    out
}

/// A JSON value with every object's members kept in document order, so a
/// duplicate (or a key in another case) overwrites as it does in Go's
/// decoder.
enum Node {
    Object(Vec<(String, Node)>),
    Leaf(&'static str, Option<String>),
}

impl Node {
    /// What Go calls this value's kind in an unmarshal error.
    fn kind(&self) -> &'static str {
        match self {
            Node::Object(_) => "object",
            Node::Leaf(kind, _) => kind,
        }
    }
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
        struct Ordered;
        impl<'de> Visitor<'de> for Ordered {
            type Value = Node;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut members = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Node>()? {
                    members.push((key, value));
                }
                Ok(Node::Object(members))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
                while seq.next_element::<Node>()?.is_some() {}
                Ok(Node::Leaf("array", None))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Node, E> {
                Ok(Node::Leaf("null", None))
            }

            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Node, E> {
                Ok(Node::Leaf("bool", None))
            }

            fn visit_i64<E: de::Error>(self, _: i64) -> Result<Node, E> {
                Ok(Node::Leaf("number", None))
            }

            fn visit_u64<E: de::Error>(self, _: u64) -> Result<Node, E> {
                Ok(Node::Leaf("number", None))
            }

            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Node, E> {
                Ok(Node::Leaf("number", None))
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Node, E> {
                Ok(Node::Leaf("string", Some(text.to_string())))
            }
        }
        deserializer.deserialize_any(Ordered)
    }
}

/// The payload's fields.
#[derive(Default)]
struct Payload {
    tool_name: String,
    command: String,
    file_path: String,
    notebook_path: String,
    patch_text: String,
}

/// Sets `field` from `value` as Go's decoder sets a string: a string sets
/// it, `null` leaves it, anything else is the first error to report.
fn set_string(field: &mut String, value: &Node, wrong: &mut Option<String>, place: &str) {
    match value {
        Node::Leaf("string", Some(text)) => field.clone_from(text),
        Node::Leaf("null", _) => {}
        other => {
            wrong.get_or_insert_with(|| {
                format!(
                    "json: cannot unmarshal {} into Go struct field {place} of type string",
                    other.kind()
                )
            });
        }
    }
}

fn decode(input: &[u8]) -> Result<Request, String> {
    // Invalid UTF-8 inside a string is replaced, as Go's decoder replaces
    // it; outside one it is a syntax error either way.
    let text = String::from_utf8_lossy(input);
    let top: Node = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let members = match top {
        Node::Object(members) => members,
        // `null` is no object, and no error: the payload stays empty.
        Node::Leaf("null", _) => Vec::new(),
        other => {
            return Err(format!(
                "json: cannot unmarshal {} into Go value of type claude.HookPayload",
                other.kind()
            ))
        }
    };
    let mut payload = Payload::default();
    let mut wrong: Option<String> = None;
    for (key, value) in members {
        match key.to_ascii_lowercase().as_str() {
            "tool_name" => set_string(
                &mut payload.tool_name,
                &value,
                &mut wrong,
                "HookPayload.tool_name",
            ),
            "tool_input" => match value {
                Node::Leaf("null", _) => {}
                Node::Object(inputs) => {
                    for (key, value) in inputs {
                        let (field, place) = match key.to_ascii_lowercase().as_str() {
                            "command" => (&mut payload.command, "ToolInput.tool_input.command"),
                            "file_path" => {
                                (&mut payload.file_path, "ToolInput.tool_input.file_path")
                            }
                            "notebook_path" => (
                                &mut payload.notebook_path,
                                "ToolInput.tool_input.notebook_path",
                            ),
                            "patchtext" => {
                                (&mut payload.patch_text, "ToolInput.tool_input.patchText")
                            }
                            _ => continue,
                        };
                        set_string(field, &value, &mut wrong, place);
                    }
                }
                other => {
                    wrong.get_or_insert_with(|| {
                        format!(
                            "json: cannot unmarshal {} into Go struct field HookPayload.tool_input of type claude.ToolInput",
                            other.kind()
                        )
                    });
                }
            },
            _ => {}
        }
    }
    match wrong {
        Some(detail) => Err(detail),
        None => Ok(request_of(payload)),
    }
}

fn request_of(payload: Payload) -> Request {
    // NotebookEdit spells its target notebook_path. An empty file path here
    // would let a notebook edit sail past every path rule.
    let file_path = if payload.file_path.is_empty() {
        payload.notebook_path
    } else {
        payload.file_path
    };
    if payload.tool_name == APPLY_PATCH {
        let file = patched_file(&payload.patch_text);
        return Request {
            tool_name: APPLY_PATCH.to_string(),
            ungated: file.is_empty(),
            file_path: file,
            ..Request::default()
        };
    }
    Request {
        shell: shell_for_tool(&payload.tool_name),
        ungated: !GATED_TOOLS.contains(&payload.tool_name.as_str()),
        tool_name: payload.tool_name,
        command: payload.command,
        file_path,
    }
}

/// The dialect a tool names, when it does: the PowerShell tool is pwsh. The
/// Bash tool runs in the user's own shell, which the payload does not say
/// (bash or zsh), so it names none and the resolver decides.
fn shell_for_tool(tool: &str) -> Option<Shell> {
    let lowered = go_text::to_lower(tool);
    (lowered.contains("powershell") || lowered.contains("pwsh")).then_some(Shell::Pwsh)
}

/// The one file an `apply_patch` patch touches; empty when it touches none
/// or several, which one request cannot carry (so it is ungated, and the
/// hook denies rather than checking half of it).
fn patched_file(patch: &str) -> String {
    static HEADER: OnceLock<Regex> = OnceLock::new();
    let header = HEADER.get_or_init(|| {
        Regex::new(r"(?m)^\*\*\* (?:Add|Update|Delete) File: (.+?)[\t\n\x0C\r ]*$")
            .expect("apply_patch's file header")
    });
    let mut found = header.captures_iter(patch);
    match (found.next(), found.next()) {
        (Some(only), None) => only[1].to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
