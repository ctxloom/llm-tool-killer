//! The codec: each payload the plugin can send as the request it is, and
//! each decision as the exit and the stderr the plugin reads.

use guard_ports::{Denied, HookEngine, Request};

use super::{OpenCode, BLOCKS};

/// What a call acts on, as these tests say it.
enum HookTarget {
    Command(String),
    Path(String),
    Ungated,
}

fn decoded(payload: &str) -> Result<Request, String> {
    OpenCode
        .decode(payload.as_bytes())
        .map_err(|why| why.code().to_string())
}

fn request(tool: &str, target: HookTarget) -> Request {
    let mut request = Request {
        tool_name: tool.to_string(),
        ..Request::default()
    };
    match target {
        HookTarget::Command(command) => request.command = command,
        HookTarget::Path(path) => request.file_path = path,
        HookTarget::Ungated => request.ungated = true,
    }
    request
}

#[test]
fn test_the_engine_is_named_opencode() {
    assert_eq!(OpenCode.name(), "opencode");
    assert_eq!(BLOCKS, 2);
}

// The call the plugin hands a before-tool hook: its event, the tool, the
// session, the call's id and its arguments.
#[test]
fn test_a_shell_call_is_its_command() {
    assert_eq!(
        decoded(
            r#"{"event":"tool.before","tool":"bash","session":"ses_1","call":"c1","args":{"command":"go test ./..."}}"#
        ),
        Ok(request(
            "bash",
            HookTarget::Command("go test ./...".to_string())
        ))
    );
}

#[test]
fn test_a_file_edit_is_its_file_path_whichever_tool_edits() {
    for tool in ["edit", "write", "multiedit"] {
        let payload = format!(
            r#"{{"event":"tool.before","tool":"{tool}","args":{{"filePath":"src/main.rs","content":"x"}}}}"#
        );
        assert_eq!(
            decoded(&payload),
            Ok(request(tool, HookTarget::Path("src/main.rs".to_string()))),
            "{tool}"
        );
    }
}

// A patch is gated by the one file it touches; one that touches none, or
// several, cannot be checked as a path and is ungated.
#[test]
fn test_a_patch_is_the_one_file_it_touches() {
    let one = "*** Begin Patch\n*** Update File: src/lib.rs  \n@@\n-a\n+b\n*** End Patch\n";
    let two = "*** Begin Patch\n*** Add File: a.rs\n+x\n*** Delete File: b.rs\n*** End Patch\n";
    for tool in ["patch", "apply_patch"] {
        let payload = |text: &str| {
            serde_json::json!({"event": "tool.before", "tool": tool, "args": {"patchText": text}})
                .to_string()
        };
        assert_eq!(
            decoded(&payload(one)),
            Ok(request(tool, HookTarget::Path("src/lib.rs".to_string())))
        );
        assert_eq!(
            decoded(&payload(two)),
            Ok(request(tool, HookTarget::Ungated)),
            "{tool}"
        );
        assert_eq!(
            decoded(&payload("nothing")),
            Ok(request(tool, HookTarget::Ungated))
        );
    }
}

// What reached the hook and cannot be read is a call that cannot be checked,
// never one nothing matches.
#[test]
fn test_a_call_that_cannot_be_read_is_ungated() {
    for (payload, tool) in [
        (r#"{"tool":"read","args":{"filePath":"a"}}"#, "read"),
        (r#"{"tool":"webfetch","args":{"url":"x"}}"#, "webfetch"),
        (r#"{"tool":"bash","args":{}}"#, "bash"),
        (r#"{"tool":"bash","args":{"command":3}}"#, "bash"),
        (r#"{"tool":"bash"}"#, "bash"),
        (r#"{"tool":"edit","args":{"content":"x"}}"#, "edit"),
        (r#"{"tool":"edit","args":{"filePath":""}}"#, "edit"),
        (r#"{"tool":"Bash","args":{"command":"ls"}}"#, "Bash"),
    ] {
        assert_eq!(
            decoded(payload),
            Ok(request(tool, HookTarget::Ungated)),
            "{payload}"
        );
    }
}

#[test]
fn test_the_event_may_be_left_out_but_not_another_trigger() {
    assert!(decoded(r#"{"tool":"bash","args":{"command":"ls"}}"#).is_ok());
    assert_eq!(
        decoded(r#"{"event":"tool.after","tool":"bash","args":{"command":"ls"}}"#),
        Err("hook-opencode-not-before-a-tool".to_string())
    );
}

#[test]
fn test_a_payload_that_is_no_call_is_refused() {
    for (payload, code) in [
        ("", "hook-opencode-not-json"),
        ("{", "hook-opencode-not-json"),
        ("not json", "hook-opencode-not-json"),
        ("[]", "hook-opencode-not-an-object"),
        ("null", "hook-opencode-not-an-object"),
        (r#""bash""#, "hook-opencode-not-an-object"),
        ("{}", "hook-opencode-no-tool"),
        (r#"{"tool":""}"#, "hook-opencode-no-tool"),
        (r#"{"tool":3}"#, "hook-opencode-no-tool"),
        (r#"{"args":{"command":"ls"}}"#, "hook-opencode-no-tool"),
    ] {
        assert_eq!(decoded(payload), Err(code.to_string()), "{payload:?}");
    }
}

// A denial is exit 2 with the reason on stderr, and nothing on stdout: the
// plugin blocks the call with what the hook said.
#[test]
fn test_a_denial_is_exit_2_with_its_reason_on_stderr() {
    assert_eq!(
        OpenCode.deny("Run tests through just.\n\nUse instead: just test"),
        Denied {
            stdout: Vec::new(),
            stderr: b"Run tests through just.\n\nUse instead: just test".to_vec(),
            exit: 2,
        }
    );
}

// Every refusal to decide is a denial: a hook that exits 1 is a hook the
// plugin reads as an allow.
#[test]
fn test_a_denial_never_exits_with_anything_the_plugin_reads_as_an_allow() {
    assert_eq!(OpenCode.deny("could not decide").exit, BLOCKS);
}
