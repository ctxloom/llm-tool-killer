//! Acceptance: a linked git worktree (its `.git` is a file) is a repository
//! root for both searches the hook makes: the rules file's and the lock
//! record's. The sibling of the main checkout, `wt`, is where a ctxloom child
//! works.

use super::lock_verbs::{commit, git, ltk, repo};
use super::locks::{denial, Project, LOCKED};

const GO_TEST_RULES: &str = "schema_version: 2
rules:
  - id: no-go-test
    match: {command: [go, test]}
    message: Run tests through just.
";

/// A linked worktree `wt` beside the checkout `proj`, with the lock on
/// `LOCKED` committed in it.
fn linked(project: &Project) {
    assert_eq!(ltk(project, "", &["lock", LOCKED]).code, 0);
    commit(project, "lock the red tests");
    git(project, &["worktree", "add", "-q", "../wt", "-b", "child"]);
}

#[test]
fn test_evaluate_edit_of_locked_path_is_denied_from_inside_a_linked_worktree() {
    let project = repo();
    linked(&project);
    let edit = project.temp.path().join("wt").join(LOCKED);
    let ran = project.claude("../wt", "Edit", &edit.display().to_string());
    assert!(denial(&ran).is_some(), "{} {}", ran.stdout, ran.stderr);
    let sub = project.claude("../wt/crates/x/src", "Write", "../tests/a.test.rs");
    assert!(denial(&sub).is_some(), "{} {}", sub.stdout, sub.stderr);
}

#[test]
fn test_locks_check_finds_the_lock_root_from_inside_a_linked_worktree() {
    let project = repo();
    linked(&project);
    assert_eq!(ltk(&project, "../wt", &["locks", "check"]).code, 0);
    assert_eq!(
        ltk(&project, "../wt/crates/x/src", &["locks", "check"]).code,
        0
    );
}

#[test]
fn test_config_search_from_a_linked_worktree_stops_at_the_worktree_root() {
    // The checkout and its worktree sit inside a directory with a rules file
    // of its own, which neither repository holds.
    let project = Project::bare();
    project.put("outer/.ltk/config.yaml", GO_TEST_RULES);
    project.put("outer/repo/README", "x\n");
    let at = |dir: &str| project.path(dir);
    for args in [
        vec!["init", "-q", "-b", "main"],
        vec!["add", "-A"],
        vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    ] {
        let out = std::process::Command::new("git")
            .args(&args)
            .current_dir(at("outer/repo"))
            .output()
            .expect("git runs");
        assert!(out.status.success(), "{args:?}");
    }
    let out = std::process::Command::new("git")
        .args(["worktree", "add", "-q", "../wt", "-b", "child"])
        .current_dir(at("outer/repo"))
        .output()
        .expect("git runs");
    assert!(out.status.success());
    let shell = |cwd: &str| {
        let payload = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"go test ./..."}}"#;
        let mut ran = project.evaluate_in(&at(cwd), &[], payload);
        ran.stdout = ran.stdout.trim().to_string();
        ran
    };
    // A `.git` directory stops the search: the outer rules are not read.
    assert_eq!(shell("outer/repo").stdout, "");
    // So does a worktree's `.git` file.
    let ran = shell("outer/wt");
    assert_eq!(
        ran.stdout, "",
        "the outer config was read from the worktree: {}",
        ran.stderr
    );
}

#[test]
fn test_config_search_from_a_submodule_still_reads_the_config_above_it() {
    // A submodule's `.git` file points into the superproject's modules
    // directory: it is not a worktree, and the search goes on past it.
    let project = Project::bare();
    project.put("outer/.ltk/config.yaml", GO_TEST_RULES);
    project.put("outer/sub/.git", "gitdir: ../.git/modules/sub\n");
    let payload = r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"go test ./..."}}"#;
    let ran = project.evaluate_in(&project.path("outer/sub"), &[], payload);
    assert!(denial(&ran).is_some(), "{} {}", ran.stdout, ran.stderr);
}
