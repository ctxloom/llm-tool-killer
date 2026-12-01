//! Acceptance: `ltk manage status` and `ltk capabilities`, as the real binary
//! answers them. Every run is in a temporary directory of its own, HOME
//! among them, so no settings file of this machine's is read, and status is
//! held to what it promises: it makes nothing.

use std::path::Path;

use file_system::{Fs, Perms};
use serde_json::{json, Value};

use std::process::Command;

use super::{binary, run_in, Isolated, Ran, Temp};

fn fs(dir: &Path) -> file_system::Os {
    file_system::Os::new(os::host(), dir).expect("a directory")
}

fn put(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    let fs = fs(root);
    fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
        .expect("a directory");
    fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
        .expect("a file");
}

/// `ltk args` in `work/proj`, HOME `work/home`: a project and a user's own
/// home that are two places.
fn apart(work: &Path, args: &[&str]) -> Ran {
    let fs = fs(work);
    for dir in ["proj", "home"] {
        fs.create_dir_all(&work.join(dir), os::Mode::DIR)
            .expect("a directory");
    }
    Ran::of(
        Command::new(binary())
            .args(args)
            .current_dir(work.join("proj"))
            .isolated(work.join("home"))
            .output()
            .expect("ltk runs"),
    )
}

/// The JSON `ltk args` answered.
fn json_of(ran: &Ran) -> Value {
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    serde_json::from_str(&ran.stdout).unwrap_or_else(|e| panic!("{e}: {}", ran.stdout))
}

/// The status of the engine's `scope` file.
fn entry(status: &Value, scope: &str) -> Value {
    status["engines"]
        .as_array()
        .expect("engines")
        .iter()
        .find(|e| e["scope"] == scope && e["engine"] == "claude-code")
        .unwrap_or_else(|| panic!("no {scope} entry: {status}"))
        .clone()
}

const STATUS: &[&str] = &["manage", "status", "--format", "json"];
const OLD_MATCHER: &str = r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}"#;

#[test]
fn test_a_project_with_no_hook_reports_nothing_installed_in_either_file() {
    let temp = Temp::new();
    let status = json_of(&apart(temp.path(), STATUS));
    assert_eq!(status["format"], 1);
    let project = entry(&status, "project");
    assert_eq!(
        project,
        json!({
            "engine": "claude-code",
            "file": ".claude/settings.json",
            "scope": "project",
            "installed": false,
            "command": null,
            "matcher_current": null,
            "source": null,
        })
    );
    let user = entry(&status, "user");
    assert_eq!(user["installed"], false);
    assert_eq!(
        user["file"],
        temp.path()
            .join("home/.claude/settings.json")
            .display()
            .to_string()
    );
}

// What `manage install` writes is reported as installed, current, and ltk's.
#[test]
fn test_what_install_wrote_is_reported_installed_current_and_ltks() {
    let temp = Temp::new();
    put(temp.path(), "proj/.claude/placeholder", "");
    let installed = apart(
        temp.path(),
        &[
            "manage",
            "install",
            "--engine",
            "claude-code",
            "--config",
            ".ltk/config.yaml",
        ],
    );
    assert_eq!(installed.code, 0, "{}", installed.stderr);
    let project = entry(&json_of(&apart(temp.path(), STATUS)), "project");
    assert_eq!(project["installed"], true);
    assert_eq!(project["command"], "ltk evaluate --config .ltk/config.yaml");
    assert_eq!(project["matcher_current"], true);
    assert_eq!(project["source"], "ltk");
    // A global install is the user's file, and not the project's.
    let global = apart(
        temp.path(),
        &[
            "manage",
            "install",
            "--engine",
            "claude-code",
            "--global",
            "--config",
            "",
        ],
    );
    assert_eq!(global.code, 0, "{}", global.stderr);
    let user = entry(&json_of(&apart(temp.path(), STATUS)), "user");
    assert_eq!(
        (user["installed"].clone(), user["command"].clone()),
        (json!(true), json!("ltk evaluate"))
    );
}

#[test]
fn test_a_stale_matcher_is_installed_and_not_current() {
    let temp = Temp::new();
    put(temp.path(), ".claude/settings.json", OLD_MATCHER);
    let project = entry(&json_of(&run_in(temp.path(), STATUS)), "project");
    assert_eq!(project["installed"], true);
    assert_eq!(project["matcher_current"], false);
    assert_eq!(project["source"], "ltk");
    // Install upgrades it, and then it is current.
    let ran = run_in(
        temp.path(),
        &[
            "manage",
            "install",
            "--engine",
            "claude-code",
            "--config",
            "",
        ],
    );
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(
        entry(&json_of(&run_in(temp.path(), STATUS)), "project")["matcher_current"],
        true
    );
}

#[test]
fn test_a_hook_written_another_way_is_other() {
    let temp = Temp::new();
    put(
        temp.path(),
        ".claude/settings.json",
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit", "hooks": [{"type": "command", "command": "ltk evaluate", "timeout": 5}]}]}}"#,
    );
    assert_eq!(
        entry(&json_of(&run_in(temp.path(), STATUS)), "project")["source"],
        "other"
    );
}

// A file that cannot be read does not stop the report: it is said, and the
// other file is reported.
#[test]
fn test_a_broken_file_is_reported_with_its_error_and_the_other_is_too() {
    let temp = Temp::new();
    put(temp.path(), ".claude/settings.json", "{");
    let status = json_of(&run_in(temp.path(), STATUS));
    let project = entry(&status, "project");
    assert_eq!(project["installed"], false);
    assert_eq!(project["error"], "parse existing settings: unexpected EOF");
    assert_eq!(entry(&status, "user")["installed"], false);
}

// Read-only: nothing is made or changed, and with HOME the working directory
// there is no lock directory, no `.claude`, nothing.
#[test]
fn test_status_creates_and_changes_nothing() {
    for existing in [false, true] {
        let temp = Temp::new();
        if existing {
            put(temp.path(), ".claude/settings.json", OLD_MATCHER);
        }
        let list = |dir: &Path| {
            let fs = fs(dir);
            let mut seen = Vec::new();
            let mut pending = vec![dir.to_path_buf()];
            while let Some(at) = pending.pop() {
                for entry in fs.read_dir(&at).expect("a directory") {
                    let path = at.join(&entry.name);
                    if fs.metadata(&path).expect("a file").kind == file_system::Kind::Dir {
                        pending.push(path.clone());
                        seen.push((path, Vec::new()));
                    } else {
                        let bytes = fs.read(&path).expect("bytes");
                        seen.push((path, bytes));
                    }
                }
            }
            seen.sort();
            seen
        };
        let before = list(temp.path());
        let ran = run_in(temp.path(), STATUS);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        assert_eq!(list(temp.path()), before, "existing: {existing}");
    }
}

// ------------------------------------------------------------ capabilities

const CAPABILITIES: &[&str] = &["capabilities", "--format", "json"];

#[test]
fn test_capabilities_says_what_this_binary_is_and_can_do() {
    let temp = Temp::new();
    let answer = json_of(&run_in(temp.path(), CAPABILITIES));
    assert_eq!(answer["format"], 1);
    let version = json_of(&run_in(temp.path(), &["version", "--format", "json"]));
    assert_eq!(answer["ltk_version"], version["version"]);
    assert_eq!(answer["config_schema_versions"], json!([0, 1, 2]));
    assert_eq!(answer["engines"], json!(["claude-code"]));
    assert_eq!(
        answer["shells"],
        json!(["sh", "bash", "zsh", "mksh", "pwsh", "cmd"])
    );
    assert!(answer["formats"]
        .as_array()
        .expect("formats")
        .contains(&json!("json")));
    assert_eq!(answer["features"]["manage_status"], true);
}

// Each command it lists is one the binary has: its help answers.
#[test]
fn test_every_command_capabilities_lists_answers_its_help() {
    let temp = Temp::new();
    let answer = json_of(&run_in(temp.path(), CAPABILITIES));
    let commands = answer["commands"].as_array().expect("commands");
    assert!(commands.len() >= 7, "{commands:?}");
    for command in commands {
        let mut args: Vec<&str> = command.as_str().expect("a command").split(' ').collect();
        args.push("--help");
        let ran = run_in(temp.path(), &args);
        assert_eq!(ran.code, 0, "{command}: {}", ran.stderr);
        assert!(ran.stdout.contains("Usage:"), "{command}");
    }
}

#[test]
fn test_capabilities_makes_nothing() {
    let temp = Temp::new();
    let ran = run_in(temp.path(), CAPABILITIES);
    assert_eq!(ran.code, 0);
    assert!(fs(temp.path())
        .read_dir(temp.path())
        .expect("a directory")
        .is_empty());
}
