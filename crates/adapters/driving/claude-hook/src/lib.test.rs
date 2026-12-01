//! The claude-code wire held to Go's `claudecode_test.go`, and the deny's
//! bytes to what Go's `json.Marshal` wrote for the same reasons.

use command_graph::Shell;
use guard_ports::HookEngine;

use super::{deny, matcher, ClaudeCode, GATED_TOOLS};

fn decode(payload: &str) -> guard_ports::Request {
    ClaudeCode
        .decode(payload.as_bytes())
        .unwrap_or_else(|e| panic!("{payload}: {}", e.code()))
}

fn undecodable(payload: &str) -> String {
    let error = ClaudeCode
        .decode(payload.as_bytes())
        .expect_err("not a payload");
    assert_eq!(error.code(), "claude-hook-undecodable");
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    catalog.message(&*error)
}

#[test]
fn test_a_command_is_decoded_with_its_tool() {
    let req = decode(
        r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"go test ./...","description":"run tests"}}"#,
    );
    assert_eq!(req.tool_name, "Bash");
    assert_eq!(req.command, "go test ./...");
    assert_eq!(req.shell, None, "the Bash tool names no dialect");
    assert!(!req.ungated);
}

// NotebookEdit spells its target notebook_path; a decode that dropped it
// would wave every notebook edit past the path rules.
#[test]
fn test_a_notebook_edit_is_gated_by_its_notebook_path() {
    let req = decode(
        r#"{"tool_name":"NotebookEdit","tool_input":{"notebook_path":"/proj/analysis.ipynb","new_source":"print(1)"}}"#,
    );
    assert_eq!(req.file_path, "/proj/analysis.ipynb");
    assert_eq!(req.command, "");
    assert!(!req.ungated);
    // file_path stands where it is given; the notebook path where it is empty.
    let req = decode(r#"{"tool_name":"Edit","tool_input":{"file_path":"a","notebook_path":"b"}}"#);
    assert_eq!(req.file_path, "a");
    let req = decode(r#"{"tool_name":"Edit","tool_input":{"file_path":"","notebook_path":"b"}}"#);
    assert_eq!(req.file_path, "b");
}

#[test]
fn test_the_powershell_tool_names_pwsh() {
    let req = decode(r#"{"tool_name":"PowerShell","tool_input":{"command":"Get-ChildItem"}}"#);
    assert_eq!(req.shell, Some(Shell::Pwsh));
    assert!(!req.ungated);
}

#[test]
fn test_every_gated_tool_is_recognised_and_in_the_matcher() {
    for tool in GATED_TOOLS {
        let req = decode(&format!(r#"{{"tool_name":"{tool}","tool_input":{{}}}}"#));
        assert!(!req.ungated, "{tool}");
        assert!(matcher().split('|').any(|m| m == tool), "{tool}");
    }
    assert_eq!(
        matcher(),
        "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit"
    );
    for tool in ["SmartEdit", "bash", "", "apply patch", "Edit "] {
        let req = decode(&format!(r#"{{"tool_name":"{tool}","tool_input":{{}}}}"#));
        assert!(req.ungated, "{tool:?} is no gated tool");
    }
}

// apply_patch, opencode's tool on this wire, is gated by the one file its
// patch touches; none or several make a request one request cannot carry.
#[test]
fn test_apply_patch_is_gated_by_the_one_file_it_touches() {
    let patch = |text: &str| {
        let payload =
            serde_json::json!({"tool_name": "apply_patch", "tool_input": {"patchText": text}});
        decode(&payload.to_string())
    };
    let one = patch("*** Begin Patch\n*** Update File: vendor/x.go\n@@\n-a\n+b\n*** End Patch");
    assert_eq!(one.file_path, "vendor/x.go");
    assert!(!one.ungated);
    assert_eq!(one.tool_name, "apply_patch");
    for headers in ["Add", "Update", "Delete"] {
        let req = patch(&format!("*** {headers} File: src/a.rs\n"));
        assert_eq!(req.file_path, "src/a.rs", "{headers}");
    }
    assert!(patch("*** Begin Patch\n*** End Patch").ungated);
    assert!(patch("*** Update File: a\n*** Delete File: b\n").ungated);
    assert!(decode(r#"{"tool_name":"apply_patch","tool_input":{}}"#).ungated);
    // Trailing whitespace is not part of the path.
    assert_eq!(
        patch("*** Update File: vendor/x.go   \n@@").file_path,
        "vendor/x.go"
    );
    // A header is a line of its own.
    assert!(patch("see *** Update File: a\n").ungated);
}

// Go's decoder: a key matches its field in any case, a later duplicate
// overwrites, null leaves a field alone, unknown keys are ignored.
#[test]
fn test_the_payload_is_read_as_gos_decoder_reads_it() {
    let req = decode(r#"{"TOOL_NAME":"Bash","Tool_Input":{"COMMAND":"go test"}}"#);
    assert_eq!(
        (req.tool_name.as_str(), req.command.as_str()),
        ("Bash", "go test")
    );
    let req = decode(r#"{"tool_name":"Bash","tool_input":{"command":"a","command":"b"}}"#);
    assert_eq!(req.command, "b");
    // Document order decides between spellings of one key.
    let req = decode(r#"{"tool_name":"Bash","tool_input":{"command":"first","COMMAND":"second"}}"#);
    assert_eq!(req.command, "second");
    let req = decode(r#"{"tool_name":"Bash","tool_input":{"COMMAND":"first","command":"second"}}"#);
    assert_eq!(req.command, "second");
    let req = decode(r#"{"tool_name":"Bash","tool_input":{"command":"keep","command":null}}"#);
    assert_eq!(req.command, "keep");
    let req = decode(r#"{"tool_name":"Bash","tool_input":null,"extra":[1,{"a":2}]}"#);
    assert_eq!(req.command, "");
    // tool_input given twice merges.
    let req = decode(
        r#"{"tool_name":"Bash","tool_input":{"command":"c"},"tool_input":{"file_path":"f"}}"#,
    );
    assert_eq!((req.command.as_str(), req.file_path.as_str()), ("c", "f"));
    // The empty payloads decode to an empty, ungated request.
    for payload in ["null", "{}", "  null\n"] {
        let req = decode(payload);
        assert_eq!(req.tool_name, "");
        assert!(req.ungated, "{payload}");
    }
}

// The shape errors are Go's own words.
#[test]
fn test_a_payload_of_the_wrong_shape_says_gos_words() {
    for (payload, want) in [
        ("[]", "json: cannot unmarshal array into Go value of type claude.HookPayload"),
        ("\"x\"", "json: cannot unmarshal string into Go value of type claude.HookPayload"),
        ("5", "json: cannot unmarshal number into Go value of type claude.HookPayload"),
        ("true", "json: cannot unmarshal bool into Go value of type claude.HookPayload"),
        (
            r#"{"tool_name":5,"tool_input":{}}"#,
            "json: cannot unmarshal number into Go struct field HookPayload.tool_name of type string",
        ),
        (
            r#"{"tool_name":"Bash","tool_input":{"command":5}}"#,
            "json: cannot unmarshal number into Go struct field ToolInput.tool_input.command of type string",
        ),
        (
            r#"{"tool_name":"Bash","tool_input":"git status"}"#,
            "json: cannot unmarshal string into Go struct field HookPayload.tool_input of type claude.ToolInput",
        ),
        (
            r#"{"tool_name":["x"],"tool_input":{"command":{}}}"#,
            "json: cannot unmarshal array into Go struct field HookPayload.tool_name of type string",
        ),
    ] {
        assert_eq!(undecodable(payload), want, "{payload}");
    }
}

// What is no JSON at all is refused, with the decoder's account.
#[test]
fn test_what_is_no_json_is_refused() {
    for payload in [
        "",
        "not json",
        "{\"tool_name\":\"Bash\"",
        "{} x",
        "\u{feff}{}",
    ] {
        assert!(!undecodable(payload).is_empty(), "{payload:?}");
    }
}

// Go's json.Marshal: the reason's `<`, `>`, `&` and the two line separators
// are `\u` escapes, other non-ASCII is as written, the keys in the struct's
// order, nothing after the closing brace. Bytes recorded from Go ltk 0.7.
#[test]
fn test_a_deny_is_the_bytes_go_wrote() {
    assert_eq!(
        deny("no force pushes <ever> & \"never\"\n\nUse instead: git push --force-with-lease"),
        "{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\",\"permissionDecisionReason\":\"no force pushes \\u003cever\\u003e \\u0026 \\\"never\\\"\\n\\nUse instead: git push --force-with-lease\"}}"
    );
    assert_eq!(
        deny("em \u{2014} dash, \u{2028} sep, ctrl \u{1}"),
        "{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\",\"permissionDecisionReason\":\"em \u{2014} dash, \\u2028 sep, ctrl \\u0001\"}}"
    );
    // The reason is left out when there is none, as `omitempty` leaves it.
    assert_eq!(
        deny(""),
        "{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\"}}"
    );
    assert_eq!(ClaudeCode.name(), "claude-code");
    assert_eq!(
        ClaudeCode.deny("x"),
        guard_ports::Denied {
            stdout: deny("x").into_bytes(),
            ..guard_ports::Denied::default()
        }
    );
}
