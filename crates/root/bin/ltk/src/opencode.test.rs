//! Acceptance: `ltk evaluate --engine opencode`, as the real binary runs it
//! for ctxloom's opencode plugin.
//!
//! - **By hand:** the payload the plugin sends a before-tool hook on the
//!   binary's stdin, and the exit and streams the plugin reads.
//! - **Through the plugin:** ctxloom's own plugin
//!   (`fixtures/ctxloom-opencode-plugin.js`, ctxloom's engine-opencode
//!   `plugin.js` copied as it is) run under node, with the authored-hooks
//!   file ctxloom's launch writes beside it naming this binary: a call the
//!   rules deny is blocked with their message, and one they allow passes.
//!   Skipped, saying so, where node is not on the PATH.
//!
//! Every run is in a temporary directory of its own, HOME among them, and
//! nothing here registers the hook anywhere.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use file_system::{Fs, Perms};

use super::{binary, Isolated, Ran, Temp};

/// ctxloom's plugin, as it is.
const PLUGIN: &str = include_str!("../fixtures/ctxloom-opencode-plugin.js");

const RULES: &str = "schema_version: 2
rules:
  - id: no-go-test
    match: {command: [go, test]}
    message: Run tests through just.
    suggest: just test
path_rules:
  - id: no-lock
    match: {path: ['*.lock']}
    message: Do not edit lock files.
";

/// A project with the rules, and a home for the session: `proj` and `home`
/// in a directory of its own.
struct Project {
    temp: Temp,
}

impl Project {
    fn new() -> Project {
        let temp = Temp::new();
        let project = Project { temp };
        project.put("proj/.ltk/config.yaml", RULES);
        project.put("home/placeholder", "");
        project
    }

    fn fs(&self) -> file_system::Os {
        file_system::Os::new(os::host(), self.temp.path()).expect("a directory")
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.temp.path().join(rel)
    }

    fn put(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.path(rel);
        let fs = self.fs();
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
        path
    }

    /// `ltk args` with `payload` on stdin, in the project, HOME its home.
    fn evaluate(&self, args: &[&str], payload: &str) -> Ran {
        let mut child = Command::new(binary())
            .args(args)
            .current_dir(self.path("proj"))
            .isolated(self.path("home"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("ltk runs");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(payload.as_bytes())
            .expect("the payload");
        Ran::of(child.wait_with_output().expect("ltk ends"))
    }
}

/// The payload ctxloom's plugin sends a before-tool hook.
fn call(tool: &str, args: &str) -> String {
    format!(
        r#"{{"event":"tool.before","tool":"{tool}","session":"ses_1","call":"c1","args":{args}}}"#
    )
}

const OPENCODE: &[&str] = &["evaluate", "--engine", "opencode"];

#[test]
fn test_a_denied_command_exits_2_with_the_rules_message_on_stderr() {
    let project = Project::new();
    let ran = project.evaluate(OPENCODE, &call("bash", r#"{"command":"go test ./..."}"#));
    assert_eq!(ran.code, 2, "{}", ran.stderr);
    assert_eq!(ran.stdout, "");
    assert_eq!(
        ran.stderr,
        "Run tests through just.\n\nUse instead: just test"
    );
}

#[test]
fn test_an_allowed_command_exits_0_and_says_nothing() {
    let project = Project::new();
    for command in ["ls -la", "git status", "go build ./..."] {
        let payload = call("bash", &format!(r#"{{"command":"{command}"}}"#));
        let ran = project.evaluate(OPENCODE, &payload);
        assert_eq!(
            (ran.code, ran.stdout.as_str(), ran.stderr.as_str()),
            (0, "", ""),
            "{command}"
        );
    }
}

#[test]
fn test_a_file_edit_is_decided_against_the_path_rules() {
    let project = Project::new();
    let denied = project.evaluate(OPENCODE, &call("edit", r#"{"filePath":"Cargo.lock"}"#));
    assert_eq!(
        (denied.code, denied.stderr.as_str()),
        (2, "Do not edit lock files.")
    );
    let allowed = project.evaluate(OPENCODE, &call("write", r#"{"filePath":"src/main.rs"}"#));
    assert_eq!((allowed.code, allowed.stderr.as_str()), (0, ""));
}

// What cannot be read is not let through: a call the hook cannot check is a
// denial, and so is a payload that is no call.
#[test]
fn test_what_cannot_be_read_is_denied_with_exit_2() {
    let project = Project::new();
    for payload in [
        call("webfetch", r#"{"url":"x"}"#),
        call("bash", "{}"),
        String::new(),
        "not json".to_string(),
        "[]".to_string(),
        r#"{"event":"tool.after","tool":"bash","args":{"command":"ls"}}"#.to_string(),
    ] {
        let ran = project.evaluate(OPENCODE, &payload);
        assert_eq!(ran.code, 2, "{payload:?}: {}", ran.stderr);
        assert_eq!(ran.stdout, "", "{payload:?}");
        assert!(!ran.stderr.trim().is_empty(), "{payload:?}: it says why");
    }
}

// A broken config is not a reason to let calls through.
#[test]
fn test_a_config_that_cannot_be_read_denies_every_call() {
    let project = Project::new();
    let missing = &[
        "evaluate",
        "--engine",
        "opencode",
        "--config",
        "no-such.yaml",
    ];
    for payload in [
        call("bash", r#"{"command":"ls"}"#),
        call("edit", r#"{"filePath":"a.rs"}"#),
    ] {
        let ran = project.evaluate(missing, &payload);
        assert_eq!(ran.code, 2, "{}", ran.stderr);
    }
    project.put("proj/.ltk/config.yaml", "rules: 3\n");
    let ran = project.evaluate(OPENCODE, &call("bash", r#"{"command":"ls"}"#));
    assert_eq!(ran.code, 2, "{}", ran.stderr);
}

// No config, nothing gated.
#[test]
fn test_with_no_config_nothing_is_gated() {
    let project = Project::new();
    project
        .fs()
        .remove_file(&project.path("proj/.ltk/config.yaml"))
        .expect("removed");
    let ran = project.evaluate(OPENCODE, &call("bash", r#"{"command":"go test ./..."}"#));
    assert_eq!(ran.code, 0, "{}", ran.stderr);
}

// An engine this binary has no adapter for is refused, and says which there
// are: not decided, and not read as an allow by a host that reads exit 48 as
// one (the plugin blocks on 2 alone).
#[test]
fn test_an_engine_there_is_no_adapter_for_is_refused() {
    let project = Project::new();
    let ran = project.evaluate(
        &["evaluate", "--engine", "emacs"],
        &call("bash", r#"{"command":"ls"}"#),
    );
    assert_eq!(ran.code, 48);
    assert_eq!(ran.stdout, "");
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(
        envelope["message"],
        "unknown --engine \"emacs\"; this ltk answers the hook of: opencode"
    );
}

// ----------------------------------------------- through ctxloom's plugin

/// Whether node runs here; when it does not, the test that asked says so.
fn node_runs() -> bool {
    let found = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !found {
        let test = std::thread::current();
        eprintln!(
            "SKIP {}: node is not on the PATH, and the plugin runs under it",
            test.name().unwrap_or("a test")
        );
    }
    found
}

/// Loads the plugin, makes each call of the file `calls` (a JSON list of
/// `{name, tool, args}`) before its tool as opencode does, and prints each
/// outcome as a JSON line: `{name, blocked, message}`.
const DRIVER: &str = r#"import { readFileSync } from "node:fs"
import { pathToFileURL } from "node:url"
const [plugin, callsFile] = process.argv.slice(2)
const at = await (await import(pathToFileURL(plugin).href)).CtxloomPlugin({})
for (const c of JSON.parse(readFileSync(callsFile, "utf8"))) {
  let line = { name: c.name, blocked: false, message: "" }
  try {
    await at["tool.execute.before"]({ tool: c.tool, sessionID: "ses_1", callID: c.name }, { args: c.args })
  } catch (e) {
    line = { name: c.name, blocked: true, message: e.message }
  }
  console.log(JSON.stringify(line))
}
await at.dispose()
"#;

/// What the plugin did with each call: its name, whether the call was
/// blocked, and the message it was blocked with.
fn through_the_plugin(
    project: &Project,
    hooks: &str,
    calls: &[(&str, &str, &str)],
) -> Vec<(String, bool, String)> {
    let plugin = project.put("home/plugins/ctxloom.js", PLUGIN);
    project.put("home/ctxloom-authored-hooks.json", hooks);
    let driver = project.put("driver.mjs", DRIVER);
    let list: Vec<serde_json::Value> = calls
        .iter()
        .map(|(name, tool, args)| {
            serde_json::json!({
                "name": name,
                "tool": tool,
                "args": serde_json::from_str::<serde_json::Value>(args).expect("JSON args"),
            })
        })
        .collect();
    let calls_file = project.put("calls.json", &serde_json::to_string(&list).expect("JSON"));
    let output = Command::new("node")
        .arg(&driver)
        .arg(&plugin)
        .arg(&calls_file)
        .current_dir(project.path("proj"))
        .env("OPENCODE_CONFIG_DIR", project.path("home"))
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .output()
        .expect("node runs");
    assert!(
        output.status.success(),
        "node ran the plugin: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .expect("UTF-8")
        .lines()
        .map(|line| {
            let line: serde_json::Value = serde_json::from_str(line).expect("a JSON line");
            (
                line["name"].as_str().expect("name").to_string(),
                line["blocked"].as_bool().expect("blocked"),
                line["message"].as_str().expect("message").to_string(),
            )
        })
        .collect()
}

/// The authored-hooks file ctxloom's launch writes for the loadout's two
/// `pre_tool` hooks, `tool: shell` and `tool: file_edit`, over this binary.
fn authored_hooks(binary: &Path, config: &str) -> String {
    let command = format!(
        "\"{}\" evaluate --engine opencode --config \"{config}\"",
        binary.display()
    );
    serde_json::json!({
        "tool.before": [
            {"command": command, "tools": ["bash"]},
            {"command": command, "tools": ["edit", "write", "patch", "multiedit"]},
        ]
    })
    .to_string()
}

// ctxloom's plugin runs the hook before each call of its tools, and a hook
// that exits 2 blocks the call with what it said: a denied `go test` is
// blocked with the rule's message, an allowed command passes.
#[test]
fn test_ctxloom_s_plugin_blocks_a_denied_go_test_with_its_message_and_passes_an_allowed_one() {
    if !node_runs() {
        return;
    }
    let project = Project::new();
    let config = project.path("proj/.ltk/config.yaml");
    let hooks = authored_hooks(binary(), &config.display().to_string());
    let outcomes = through_the_plugin(
        &project,
        &hooks,
        &[
            ("go-test", "bash", r#"{"command":"go test ./..."}"#),
            ("ls", "bash", r#"{"command":"ls -la"}"#),
            ("git-status", "bash", r#"{"command":"git status"}"#),
            ("lock", "edit", r#"{"filePath":"Cargo.lock"}"#),
            (
                "source",
                "write",
                r#"{"filePath":"src/main.rs","content":"x"}"#,
            ),
            // A tool the hooks are not narrowed to is not sent to them.
            ("read", "read", r#"{"filePath":"Cargo.lock"}"#),
        ],
    );
    let blocked = |name: &str| {
        outcomes
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, blocked, message)| (*blocked, message.as_str()))
            .expect("an outcome")
    };
    assert_eq!(
        blocked("go-test"),
        (true, "Run tests through just.\n\nUse instead: just test")
    );
    assert_eq!(blocked("ls"), (false, ""));
    assert_eq!(blocked("git-status"), (false, ""));
    assert_eq!(blocked("lock"), (true, "Do not edit lock files."));
    assert_eq!(blocked("source"), (false, ""));
    assert_eq!(blocked("read"), (false, ""));
}

// A hook that cannot decide blocks: the plugin lets a call through on any
// exit but 2, so a config that cannot be read must not be one.
#[test]
fn test_ctxloom_s_plugin_blocks_every_call_when_the_config_cannot_be_read() {
    if !node_runs() {
        return;
    }
    let project = Project::new();
    let missing = project.path("proj/no-such.yaml");
    let hooks = authored_hooks(binary(), &missing.display().to_string());
    let outcomes = through_the_plugin(
        &project,
        &hooks,
        &[
            ("ls", "bash", r#"{"command":"ls"}"#),
            ("edit", "edit", r#"{"filePath":"a.rs"}"#),
        ],
    );
    assert!(
        outcomes
            .iter()
            .all(|(_, blocked, message)| *blocked && !message.is_empty()),
        "{outcomes:?}"
    );
}

// A patch of one file is that file's edit; of several, it cannot be checked
// as a path and is blocked, saying so.
#[test]
fn test_ctxloom_s_plugin_blocks_a_patch_by_the_file_it_touches() {
    if !node_runs() {
        return;
    }
    let project = Project::new();
    let config = project.path("proj/.ltk/config.yaml");
    let hooks = authored_hooks(binary(), &config.display().to_string());
    let one = serde_json::json!({"patchText": "*** Begin Patch\n*** Update File: Cargo.lock\n@@\n-a\n+b\n*** End Patch\n"});
    let fine = serde_json::json!({"patchText": "*** Begin Patch\n*** Update File: src/lib.rs\n@@\n-a\n+b\n*** End Patch\n"});
    let two = serde_json::json!({"patchText": "*** Begin Patch\n*** Add File: a.rs\n+x\n*** Add File: b.rs\n+y\n*** End Patch\n"});
    let (one, fine, two) = (one.to_string(), fine.to_string(), two.to_string());
    let outcomes = through_the_plugin(
        &project,
        &hooks,
        &[
            ("lock", "patch", &one),
            ("fine", "patch", &fine),
            ("two", "patch", &two),
        ],
    );
    assert_eq!(
        outcomes[0],
        (
            "lock".to_string(),
            true,
            "Do not edit lock files.".to_string()
        )
    );
    assert_eq!(outcomes[1], ("fine".to_string(), false, String::new()));
    assert!(
        outcomes[2].1
            && outcomes[2]
                .2
                .contains("could not read opencode tool \"patch\""),
        "{:?}",
        outcomes[2]
    );
}
