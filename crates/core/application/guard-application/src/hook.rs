//! `evaluate`, for a hook host's adapter: the payload its adapter reads is
//! decided as `check` decides a command or a file edit, and answered as the
//! host's protocol reads an answer. Every way of not deciding is a denial in
//! that protocol: a hook that fails is read by a host as an allow, so none
//! may fail.

use command_graph::Shell;
use guard_ports::{HookAdapter, HookOutput, HookResponse, HookTarget};

use crate::check::{check, CheckRequest, Checked, Wiring};
use crate::decide::Target;
use crate::{Refused, UngatedTool};

/// What `evaluate` is asked besides the payload.
#[derive(Copy, Clone, Debug, Default)]
pub struct HookCall<'a> {
    /// `--config`: the file to read, else the nearest is searched for.
    pub config: Option<&'a str>,
    /// `--shell`, as written.
    pub shell: Option<&'a str>,
}

/// The answer to the payload `input` of `adapter`'s host.
pub fn evaluate_hook(
    adapter: &dyn HookAdapter,
    input: &[u8],
    call: HookCall<'_>,
    wiring: &Wiring<'_>,
) -> HookOutput {
    let deny = |reason: String| adapter.encode(&HookResponse::denied(reason));
    let request = match adapter.decode(input) {
        Ok(request) => request,
        Err(why) => return deny(wiring.words.message(&*why)),
    };
    let target = match &request.target {
        HookTarget::Command(command) => Target::Command(command),
        HookTarget::Path(path) => Target::Path(path),
        HookTarget::Ungated => {
            let why = UngatedTool {
                engine: adapter.name().to_string(),
                tool: request.tool.clone(),
            };
            let mut reason = wiring.words.message(&why);
            if let Some(fix) = wiring.words.fix(&why) {
                reason.push_str(&format!("\n  fix: {fix}"));
            }
            return deny(reason);
        }
    };
    // The operator's `--shell` outranks the dialect the host's tool implies.
    let shell = call.shell.or(request.shell.map(Shell::name));
    let asked = CheckRequest {
        target,
        config: call.config,
        shell,
        upgrade: false,
    };
    match check(asked, wiring) {
        Ok(Checked {
            answer,
            note,
            warnings,
        }) => {
            let response = HookResponse {
                allow: answer.decision == "allow",
                reason: answer.message,
                suggest: answer.suggestion,
                unanalyzed: !answer.analyzed,
                parse_error: answer.parse_error,
            };
            let mut output = adapter.encode(&response);
            // What is said beside an allow; a denial's stderr is its reason,
            // which the host shows the agent, and says nothing else.
            if response.allow {
                let said = note
                    .iter()
                    .map(|note| format!("ltk: {}\n", wiring.words.message(&**note)))
                    .chain(warnings.iter().map(|warning| {
                        format!("ltk: warning: {}\n", wiring.words.message(&**warning))
                    }));
                for line in said {
                    output.stderr.extend_from_slice(line.as_bytes());
                }
            }
            output
        }
        // A config that cannot be read is no reason to let a call through.
        Err(Refused::Failed(why) | Refused::Declined(why)) => deny(wiring.words.message(&*why)),
    }
}

#[cfg(test)]
#[path = "hook.test.rs"]
mod tests;
