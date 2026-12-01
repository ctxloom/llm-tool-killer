//! Acceptance: the denial log, as the real binary writes and reads it. The
//! log is opt-in (`defaults.log_denials: true`); each denial is a line of
//! `.ltk/denials.jsonl` beside the state file; `ltk log` reads it back; a log
//! that cannot be written changes nothing of the decision. Every run is in a
//! temporary project and HOME of its own.

use std::path::Path;

use file_system::{Fs, Perms};
use serde_json::Value;

use super::{run_in, Ran, Temp};

const ON: &str = "schema_version: 2\ndefaults:\n  log_denials: true\nrules:\n  - id: no-go-test\n    message: Use just.\n    match: {command: [go, test]}\npath_rules:\n  - id: no-lock\n    message: No lock edits.\n    match: {path: ['*.lock']}\n";
const OFF: &str = "schema_version: 2\nrules:\n  - id: no-go-test\n    message: Use just.\n    match: {command: [go, test]}\n";
/// A token that looks random, 40 characters, in pieces so no scanner reads
/// the test as a leak.
fn secret() -> String {
    ["Zk3Qx9Lp2V", "b7Nm4Rt8Yc", "1Wd6Hf5Js0", "Ga3Uo9Ie2x"].concat()
}

fn fs(dir: &Path) -> file_system::Os {
    file_system::Os::new(os::host(), dir).expect("a directory")
}

fn project(config: &str) -> Temp {
    let temp = Temp::new();
    let fs = fs(temp.path());
    fs.create_dir_all(&temp.path().join(".ltk"), os::Mode::DIR)
        .expect("a directory");
    fs.write_atomic(
        &temp.path().join(".ltk/config.yaml"),
        config.as_bytes(),
        Perms::Exact(os::Mode::FILE),
    )
    .expect("a config");
    temp
}

fn check(temp: &Temp, command: &str) -> Ran {
    run_in(
        temp.path(),
        &["check", "--command", command, "--format", "json"],
    )
}

/// The lines of the log, as JSON; none when there is no log.
fn logged(temp: &Temp) -> Vec<Value> {
    fs(temp.path())
        .read_to_string(&temp.path().join(".ltk/denials.jsonl"))
        .map(|text| {
            text.lines()
                .map(|line| serde_json::from_str(line).expect("a JSON line"))
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn test_with_logging_off_nothing_is_written() {
    let temp = project(OFF);
    let ran = check(&temp, "go test ./...");
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(
        ran.stdout.contains("\"decision\": \"deny\""),
        "{}",
        ran.stdout
    );
    assert!(logged(&temp).is_empty());
    let names: Vec<_> = fs(temp.path())
        .read_dir(&temp.path().join(".ltk"))
        .expect("a directory")
        .into_iter()
        .map(|entry| entry.name.to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["config.yaml"]);
}

#[test]
fn test_with_logging_on_each_denial_is_a_line_and_an_allow_is_none() {
    let temp = project(ON);
    for command in ["go test ./...", "ls -la", "go test -v"] {
        assert_eq!(check(&temp, command).code, 0);
    }
    let lines = logged(&temp);
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["rule_id"], "no-go-test");
    assert_eq!(lines[0]["kind"], "command");
    assert_eq!(lines[0]["decision"], "deny");
    assert_eq!(lines[0]["shell"], "bash");
    assert_eq!(lines[0]["command"], "go test ./...");
    assert!(lines[0]["time"].as_str().expect("a time").ends_with('Z'));
    let path = run_in(
        temp.path(),
        &["check", "--path", "Cargo.lock", "--format", "json"],
    );
    assert_eq!(path.code, 0);
    let lines = logged(&temp);
    assert_eq!(
        (lines[2]["kind"].clone(), lines[2]["command"].clone()),
        ("path".into(), "Cargo.lock".into())
    );
}

// `ltk log` reads the log back: oldest first, from a time on.
#[test]
fn test_ltk_log_reads_the_denials_back() {
    let temp = project(ON);
    check(&temp, "go test ./...");
    check(&temp, "go test -v");
    let ran = run_in(temp.path(), &["log", "--format", "json"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let answer: Value = serde_json::from_str(&ran.stdout).expect("JSON");
    assert_eq!(answer["format"], 1);
    assert_eq!(answer["denials"].as_array().expect("denials").len(), 2);
    assert_eq!(answer["denials"][1]["command"], "go test -v");
    assert_eq!(answer["skipped"], 0);
    let later = run_in(
        temp.path(),
        &["log", "--format", "json", "--since", "2999-01-01"],
    );
    let answer: Value = serde_json::from_str(&later.stdout).expect("JSON");
    assert_eq!(answer["denials"], serde_json::json!([]));
    let from_the_start = run_in(
        temp.path(),
        &["log", "--format", "json", "--since", "2000-01-01T00:00:00Z"],
    );
    let answer: Value = serde_json::from_str(&from_the_start.stdout).expect("JSON");
    assert_eq!(answer["denials"].as_array().expect("denials").len(), 2);
}

#[test]
fn test_ltk_log_with_no_log_or_no_config_is_an_empty_list() {
    for temp in [project(OFF), Temp::new()] {
        let ran = run_in(temp.path(), &["log", "--format", "json"]);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let answer: Value = serde_json::from_str(&ran.stdout).expect("JSON");
        assert_eq!(answer["denials"], serde_json::json!([]));
    }
}

#[test]
fn test_ltk_log_refuses_a_since_that_is_no_time() {
    let temp = project(ON);
    let ran = run_in(
        temp.path(),
        &["log", "--since", "yesterday", "--format", "json"],
    );
    assert_eq!(ran.code, 48);
    assert_eq!(ran.stdout, "");
}

// What looks like a secret is not recorded, and a long command is cut.
#[test]
fn test_the_command_in_the_log_is_masked_and_cut() {
    let temp = project(ON);
    check(&temp, &format!("go test -token={}", secret()));
    let text = fs(temp.path())
        .read_to_string(&temp.path().join(".ltk/denials.jsonl"))
        .expect("the log");
    assert!(!text.contains(&secret()), "{text}");
    assert!(text.contains("go test -token=[masked:40]"), "{text}");
    check(&temp, &format!("go test {}", "x ".repeat(300)));
    let lines = logged(&temp);
    assert_eq!(
        lines[1]["command"]
            .as_str()
            .expect("a command")
            .chars()
            .count(),
        200
    );
}

// A log that cannot be written changes nothing of the decision: the same
// answer, the same exit, and one note.
#[test]
fn test_a_log_that_cannot_be_written_is_one_note_and_the_same_decision() {
    let good = project(ON);
    let fine = check(&good, "go test ./...");
    let broken = project(ON);
    // A directory where the log should be.
    fs(broken.path())
        .create_dir_all(&broken.path().join(".ltk/denials.jsonl"), os::Mode::DIR)
        .expect("a directory");
    let ran = check(&broken, "go test ./...");
    assert_eq!(ran.code, fine.code);
    let (said, was): (Value, Value) = (
        serde_json::from_str(&ran.stdout).expect("JSON"),
        serde_json::from_str(&fine.stdout).expect("JSON"),
    );
    assert_eq!(said["decision"], was["decision"]);
    assert_eq!(said["message"], was["message"]);
    assert_eq!(said["rule_id"], was["rule_id"]);
    assert_eq!(
        ran.stderr
            .matches("could not append the denial to the denial log")
            .count(),
        1,
        "{}",
        ran.stderr
    );
    assert_eq!(fine.stderr, "");
}
