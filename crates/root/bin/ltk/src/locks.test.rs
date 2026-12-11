//! Acceptance: the test lock, through `ltk evaluate` as the real binary runs
//! it. A project's `.ltk/locks.yaml` refuses an agent's edit of a locked
//! file, in both hook wires, and closes the record (and, once a lock exists,
//! the rules) to edits.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use file_system::{Fs, Perms};
use test_locks::{hash, Entry, LockFile};

use super::{binary, Isolated, Ran, Temp};

pub(super) const COMMIT: &str = "1a2b3c4";
pub(super) const LOCKED: &str = "crates/x/tests/a.test.rs";

/// A project with a rules file and one locked test, `proj`, and a `home`.
pub(super) struct Project {
    pub(super) temp: Temp,
}

impl Project {
    pub(super) fn bare() -> Project {
        let project = Project { temp: Temp::new() };
        project.put("home/placeholder", "");
        project
    }

    pub(super) fn new() -> Project {
        let project = Project::bare();
        project.put("proj/.ltk/config.yaml", "schema_version: 2\n");
        project.put(&format!("proj/{LOCKED}"), "assert_eq!(1, 2);\n");
        project.put("proj/.ltk/locks.yaml", &Project::record(&[LOCKED]));
        project
    }

    /// A lock record holding `paths`, locked at the content `new` writes.
    fn record(paths: &[&str]) -> String {
        let mut file = LockFile::default();
        for path in paths {
            file.lock(Entry {
                path: (*path).to_string(),
                hash: hash(b"assert_eq!(1, 2);\n"),
                commit: COMMIT.to_string(),
            });
        }
        file.render()
    }

    pub(super) fn path(&self, rel: &str) -> PathBuf {
        self.temp.path().join(rel)
    }

    pub(super) fn put(&self, rel: &str, text: &str) -> PathBuf {
        let path = self.path(rel);
        let fs = file_system::Os::new(os::host(), self.temp.path()).expect("a directory");
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
        path
    }

    /// `ltk evaluate <engine args>` in `proj/<cwd>` with `payload` on stdin.
    pub(super) fn evaluate(&self, cwd: &str, args: &[&str], payload: &str) -> Ran {
        let mut child = Command::new(binary())
            .arg("evaluate")
            .args(args)
            .current_dir(self.path("proj").join(cwd))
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

    /// `ltk evaluate <args>` in the directory `cwd`, `payload` on stdin.
    pub(super) fn evaluate_in(&self, cwd: &std::path::Path, args: &[&str], payload: &str) -> Ran {
        let mut child = Command::new(binary())
            .arg("evaluate")
            .args(args)
            .current_dir(cwd)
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

    /// A claude edit of `file` by `tool`.
    pub(super) fn claude(&self, cwd: &str, tool: &str, file: &str) -> Ran {
        let payload = format!(
            r#"{{"hook_event_name":"PreToolUse","tool_name":"{tool}","tool_input":{{"file_path":{}}}}}"#,
            serde_json::to_string(file).expect("a string")
        );
        self.evaluate(cwd, &[], &payload)
    }

    pub(super) fn absolute(&self, rel: &str) -> String {
        self.path("proj").join(rel).display().to_string()
    }
}

/// What a claude deny says, or none for an allow.
pub(super) fn denial(ran: &Ran) -> Option<String> {
    if ran.stdout.is_empty() {
        return None;
    }
    let wire: serde_json::Value = serde_json::from_str(&ran.stdout).expect("a deny is JSON");
    let output = &wire["hookSpecificOutput"];
    assert_eq!(output["permissionDecision"], "deny", "{}", ran.stdout);
    Some(
        output["permissionDecisionReason"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
    )
}

#[test]
fn test_evaluate_edit_of_locked_path_denies_with_test_lock_code() {
    let project = Project::new();
    let ran = project.claude("", "Edit", &project.absolute(LOCKED));
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let reason = denial(&ran).expect("the edit is denied");
    assert!(reason.contains("test-lock:"), "{reason}");
    assert!(reason.contains(LOCKED), "{reason}");
    assert!(reason.contains(COMMIT), "{reason}");
    assert!(reason.contains("Stop and ask the owner"), "{reason}");
    assert!(reason.contains("unlock"), "{reason}");
}

#[test]
fn test_evaluate_every_file_edit_tool_is_refused_on_a_locked_path() {
    let project = Project::new();
    for tool in ["Edit", "Write", "MultiEdit"] {
        let ran = project.claude("", tool, &project.absolute(LOCKED));
        assert!(denial(&ran).is_some(), "{tool}: {}", ran.stdout);
    }
}

#[test]
fn test_evaluate_locked_path_is_found_from_a_subdirectory_by_a_relative_path() {
    let project = Project::new();
    project.put("proj/crates/x/src/lib.rs", "");
    let ran = project.claude("crates/x/src", "Write", "../tests/a.test.rs");
    assert!(denial(&ran).is_some(), "{}", ran.stdout);
}

#[test]
fn test_evaluate_edit_of_unlocked_path_allows() {
    let project = Project::new();
    for file in [
        "crates/x/tests/b.test.rs",
        "crates/x/src/lib.rs",
        "tests/a.test.rs",
    ] {
        let ran = project.claude("", "Edit", &project.absolute(file));
        assert_eq!((ran.code, ran.stdout.as_str()), (0, ""), "{file}");
    }
}

#[test]
fn test_evaluate_a_path_that_ends_like_a_locked_path_but_is_elsewhere_allows() {
    let project = Project::new();
    let ran = project.claude(
        "",
        "Edit",
        &project.absolute("vendor/crates/x/tests/a.test.rs"),
    );
    assert_eq!(ran.stdout, "");
}

#[test]
fn test_evaluate_edit_of_lock_file_denies_even_when_it_holds_no_entries() {
    let project = Project::new();
    project.put("proj/.ltk/locks.yaml", &LockFile::default().render());
    for tool in ["Edit", "Write"] {
        let ran = project.claude("", tool, &project.absolute(".ltk/locks.yaml"));
        let reason = denial(&ran).unwrap_or_else(|| panic!("{tool} allowed: {}", ran.stderr));
        assert!(reason.contains("test-lock:"), "{reason}");
    }
}

#[test]
fn test_evaluate_edit_of_rules_denies_once_a_lock_exists_and_allows_before() {
    let project = Project::new();
    let rules = project.absolute(".ltk/config.yaml");
    assert!(denial(&project.claude("", "Edit", &rules)).is_some());
    project.put("proj/.ltk/locks.yaml", &LockFile::default().render());
    assert_eq!(project.claude("", "Edit", &rules).stdout, "");
}

#[test]
fn test_evaluate_lock_is_kept_by_hash_and_path_whatever_commit_it_names() {
    let project = Project::new();
    let record = Project::record(&[LOCKED]).replace(COMMIT, "deadbee");
    project.put("proj/.ltk/locks.yaml", &record);
    let reason = denial(&project.claude("", "Edit", &project.absolute(LOCKED))).expect("denied");
    assert!(reason.contains("deadbee"), "{reason}");
}

#[test]
fn test_evaluate_lock_file_alone_gates_a_project_with_no_rules_file() {
    let project = Project::bare();
    project.put("proj/.git/HEAD", "ref: refs/heads/main\n");
    project.put("proj/.ltk/locks.yaml", &Project::record(&[LOCKED]));
    let ran = project.claude("", "Edit", &project.absolute(LOCKED));
    assert!(denial(&ran).is_some(), "{}", ran.stdout);
}

#[test]
fn test_evaluate_corrupt_lock_file_denies_edits_instead_of_letting_them_through() {
    let project = Project::new();
    project.put("proj/.ltk/locks.yaml", "locks: 3\n");
    let ran = project.claude("", "Edit", &project.absolute("crates/x/src/lib.rs"));
    let reason = denial(&ran).expect("a lock file that cannot be read denies");
    assert!(reason.contains("lock file"), "{reason}");
}

#[test]
fn test_evaluate_opencode_edit_of_locked_path_exits_2_with_the_reason() {
    let project = Project::new();
    let opencode = ["--engine", "opencode"];
    for (tool, args) in [
        (
            "edit",
            format!(r#"{{"filePath":{:?}}}"#, project.absolute(LOCKED)),
        ),
        (
            "write",
            format!(r#"{{"filePath":{:?}}}"#, project.absolute(LOCKED)),
        ),
        (
            "patch",
            format!(
                r#"{{"patchText":"*** Begin Patch\n*** Update File: {LOCKED}\n@@\n-a\n+b\n*** End Patch"}}"#
            ),
        ),
    ] {
        let payload = format!(
            r#"{{"event":"tool.before","tool":"{tool}","session":"s","call":"c","args":{args}}}"#
        );
        let ran = project.evaluate("", &opencode, &payload);
        assert_eq!(ran.code, 2, "{tool}: {}", ran.stderr);
        assert!(ran.stderr.contains("test-lock:"), "{tool}: {}", ran.stderr);
    }
}

#[test]
fn test_evaluate_opencode_edit_of_unlocked_path_allows() {
    let project = Project::new();
    let payload = format!(
        r#"{{"event":"tool.before","tool":"edit","args":{{"filePath":{:?}}}}}"#,
        project.absolute("src/lib.rs")
    );
    let ran = project.evaluate("", &["--engine", "opencode"], &payload);
    assert_eq!((ran.code, ran.stderr.as_str()), (0, ""));
}

impl Project {
    /// A claude shell call of `command`.
    pub(super) fn shell(&self, command: &str) -> Ran {
        let payload = format!(
            r#"{{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{{"command":{}}}}}"#,
            serde_json::to_string(command).expect("a string")
        );
        self.evaluate("", &[], &payload)
    }
}

#[test]
fn test_evaluate_shell_ltk_unlock_denies() {
    let project = Project::new();
    for command in [
        "ltk unlock crates/x/tests/a.test.rs",
        "cd crates && ltk unlock x/tests/a.test.rs",
        "bash -c 'ltk unlock crates/x/tests/a.test.rs'",
        "/usr/local/bin/ltk unlock crates/x/tests/a.test.rs",
        "ltk --format json unlock crates/x/tests/a.test.rs",
    ] {
        let ran = project.shell(command);
        let reason = denial(&ran).unwrap_or_else(|| panic!("{command} was allowed"));
        assert!(reason.contains("test-lock:"), "{command}: {reason}");
        assert!(reason.contains("owner"), "{command}: {reason}");
    }
}

#[test]
fn test_evaluate_shell_ltk_unlock_denies_in_a_project_with_no_rules_or_locks() {
    let project = Project::bare();
    project.put("proj/.git/HEAD", "ref: refs/heads/main\n");
    assert!(denial(&project.shell("ltk unlock a.test.rs")).is_some());
}

#[test]
fn test_evaluate_shell_ltk_lock_allows() {
    let project = Project::new();
    for command in [
        "ltk lock crates/x/tests/b.test.rs",
        "ltk locks check",
        "ltk version",
        "echo unlock",
        "git status",
    ] {
        let ran = project.shell(command);
        assert_eq!((ran.code, ran.stdout.as_str()), (0, ""), "{command}");
    }
}
