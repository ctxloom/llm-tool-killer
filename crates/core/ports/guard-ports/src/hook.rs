//! The hook port: what a hook host (Claude Code, opencode) sends and
//! expects, as `evaluate` reads and answers it. An adapter translates one
//! host's payload into a [`HookRequest`] and a decision into the streams and
//! exit code the host's protocol demands (Go's `engine.Adapter`); the
//! decision in between is the application's.

use std::io;

use coded_diagnostic::Diagnostic;
use command_graph::Shell;

/// What the host asks to have checked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HookRequest {
    /// The host's name for the tool.
    pub tool: String,
    pub target: HookTarget,
    /// The dialect the host's tool implies, when it names one.
    pub shell: Option<Shell>,
}

/// The one thing a call acts on.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HookTarget {
    /// A shell command.
    Command(String),
    /// The file an edit targets.
    Path(String),
    /// The call reached the hook, but its tool or its payload is not one the
    /// adapter can read: no rule can be evaluated against it.
    Ungated,
}

/// What was decided.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HookResponse {
    pub allow: bool,
    pub reason: String,
    pub suggest: String,
    /// Allowed without the command being fully analyzed.
    pub unanalyzed: bool,
    pub parse_error: String,
}

impl HookResponse {
    /// A denial for `reason` alone.
    pub fn denied(reason: impl Into<String>) -> HookResponse {
        HookResponse {
            reason: reason.into(),
            ..HookResponse::default()
        }
    }

    /// The reason and the suggestion as one human-facing text, never empty:
    /// a deny that says nothing tells the agent no way to comply.
    pub fn message(&self) -> String {
        match (self.reason.as_str(), self.suggest.as_str()) {
            ("", "") => {
                "denied by ltk (no reason or suggested alternative was configured for this rule)"
                    .to_string()
            }
            (reason, "") => reason.to_string(),
            ("", suggest) => format!("Use instead: {suggest}"),
            (reason, suggest) => format!("{reason}\n\nUse instead: {suggest}"),
        }
    }

    /// The line said beside an allow that was reached without the command
    /// being analyzed, so that is never the same as "checked, nothing
    /// matched".
    pub fn unanalyzed_note(&self) -> String {
        let detail = if self.parse_error.is_empty() {
            "reason unavailable"
        } else {
            &self.parse_error
        };
        format!(
            "ltk: could not fully analyze this command ({detail}); allowed per defaults.on_parse_error (default: allow)\n"
        )
    }
}

/// What a hook host is answered with: the bytes of each stream, and the exit
/// code its protocol reads.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HookOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit: u8,
}

/// One hook host's protocol.
pub trait HookAdapter {
    /// The name `--engine` takes.
    fn name(&self) -> &'static str;

    /// The payload the host sent on stdin, or why it cannot be read.
    ///
    /// # Errors
    /// The payload is not one this host sends.
    fn decode(&self, input: &[u8]) -> Result<HookRequest, Box<dyn Diagnostic>>;

    /// `response` as the host reads it. A denial is the host's own way of
    /// blocking a call, and every refusal to decide is one.
    fn encode(&self, response: &HookResponse) -> HookOutput;
}

/// Where the payload comes from: the hook's standard input.
pub trait HookInput {
    /// Everything the host wrote.
    ///
    /// # Errors
    /// The input could not be read.
    fn read(&self) -> io::Result<Vec<u8>>;
}

/// No input at all.
pub struct NoInput;

impl HookInput for NoInput {
    fn read(&self) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }
}
