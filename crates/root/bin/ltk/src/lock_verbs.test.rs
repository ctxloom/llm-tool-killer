//! Acceptance: `ltk lock`, `ltk unlock` and `ltk locks check`, run as the
//! real binary in a scratch git repository, and what they leave in
//! `.ltk/locks.yaml` as the hook then reads it.

use std::process::Command;

use test_locks::{hash, LockFile};

use super::locks::{denial, Project, LOCKED};
use super::{binary, Isolated, Ran};

const TEST_BODY: &str = "assert_eq!(1, 2);\n";

/// A project that is a git repository with `LOCKED` committed.
pub(super) fn repo() -> Project {
    let project = Project::bare();
    project.put("proj/.ltk/config.yaml", "schema_version: 2\n");
    project.put(&format!("proj/{LOCKED}"), TEST_BODY);
    project.put("proj/crates/x/src/lib.rs", "pub fn x() {}\n");
    git(&project, &["init", "-q", "-b", "red"]);
    commit(&project, "red tests");
    project
}

pub(super) fn git(project: &Project, args: &[&str]) -> Ran {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(project.path("proj"))
        .isolated(project.path("home"))
        .output()
        .expect("git runs");
    let ran = Ran::of(output);
    assert!(ran.ok, "git {args:?}: {}", ran.stderr);
    ran
}

pub(super) fn commit(project: &Project, message: &str) -> String {
    git(project, &["add", "-A"]);
    git(project, &["commit", "-q", "-m", message]);
    head(project)
}

fn head(project: &Project) -> String {
    git(project, &["rev-parse", "HEAD"])
        .stdout
        .trim()
        .to_string()
}

/// `ltk <args>` in `proj/<cwd>`.
pub(super) fn ltk(project: &Project, cwd: &str, args: &[&str]) -> Ran {
    let output = Command::new(binary())
        .args(args)
        .current_dir(project.path("proj").join(cwd))
        .isolated(project.path("home"))
        .output()
        .expect("ltk runs");
    Ran::of(output)
}

fn disk(project: &Project) -> file_system::Os {
    file_system::Os::new(os::host(), project.temp.path()).expect("a directory")
}

fn record(project: &Project) -> LockFile {
    let path = project.path("proj/.ltk/locks.yaml");
    let text = file_system::Fs::read_to_string(&disk(project), &path).expect("the record");
    LockFile::parse(&text).expect("a lock record")
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[test]
fn test_lock_records_the_path_the_content_hash_and_the_head_commit() {
    let project = repo();
    let ran = ltk(&project, "", &["lock", LOCKED]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let record = record(&project);
    let entry = record.find(LOCKED).expect("an entry");
    assert_eq!(entry.hash, hash(TEST_BODY.as_bytes()));
    assert_eq!(entry.commit, head(&project));
}

#[test]
fn test_lock_reads_a_relative_path_from_a_subdirectory() {
    let project = repo();
    let ran = ltk(&project, "crates/x/src", &["lock", "../tests/a.test.rs"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert!(record(&project).find(LOCKED).is_some());
}

#[test]
fn test_evaluate_edit_after_lock_denies_and_after_unlock_allows() {
    let project = repo();
    let edit = project.absolute(LOCKED);
    assert_eq!(project.claude("", "Edit", &edit).stdout, "");
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    assert!(denial(&project.claude("", "Edit", &edit)).is_some());
    let unlocked = ltk(&project, "", &["unlock", LOCKED]);
    assert_eq!(unlocked.code, 0, "{}", unlocked.stderr);
    assert_eq!(project.claude("", "Edit", &edit).stdout, "");
    assert!(record(&project).entries().is_empty());
}

#[test]
fn test_lock_survives_an_amended_commit_because_it_is_kept_by_hash_and_path() {
    let project = repo();
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    let before = head(&project);
    git(
        &project,
        &["commit", "-q", "--amend", "-m", "red tests, reworded"],
    );
    assert_ne!(head(&project), before, "the amend made a new commit id");
    assert!(denial(&project.claude("", "Edit", &project.absolute(LOCKED))).is_some());
    assert_eq!(ltk(&project, "", &["locks", "check"]).code, 0);
}

#[test]
fn test_lock_commit_locks_only_test_globs_and_reports_the_rest() {
    let project = repo();
    project.put("proj/src/x.rs", "pub fn x() {}\n");
    project.put("proj/src/x.test.rs", "fn t() {}\n");
    project.put("proj/features/x.feature", "Feature: x\n");
    let red = commit(&project, "red x");
    let ran = ltk(
        &project,
        "",
        &["lock", "--commit", &red, "--format", "json"],
    );
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let paths: Vec<String> = record(&project)
        .entries()
        .iter()
        .map(|e| e.path.clone())
        .collect();
    assert_eq!(paths, ["features/x.feature", "src/x.test.rs"]);
    assert!(record(&project).entries().iter().all(|e| e.commit == red));
    let answer = json(&ran.stdout);
    assert_eq!(answer["skipped"][0]["path"], "src/x.rs", "{}", ran.stdout);
}

#[test]
fn test_lock_file_with_inline_test_module_is_refused_with_its_code() {
    let project = repo();
    project.put(
        "proj/src/y.rs",
        "pub fn y() {}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n",
    );
    commit(&project, "y");
    let ran = ltk(&project, "", &["--format", "json", "lock", "src/y.rs"]);
    assert_eq!(ran.code, 48, "{}", ran.stdout);
    assert_eq!(
        json(&ran.stderr)["code"],
        "test-locks-inline-test-module",
        "{}",
        ran.stderr
    );
    let written = file_system::Fs::metadata(&disk(&project), &project.path("proj/.ltk/locks.yaml"));
    assert!(written.is_err(), "no record is written");
}

#[test]
fn test_lock_refuses_a_production_file_a_missing_file_and_a_path_outside_the_project() {
    let project = repo();
    for (path, code) in [
        ("crates/x/src/lib.rs", "test-locks-not-a-test-file"),
        ("crates/x/tests/none.test.rs", "test-locks-no-such-file"),
        ("../elsewhere.test.rs", "test-locks-outside-project"),
    ] {
        let ran = ltk(&project, "", &["--format", "json", "lock", path]);
        assert_eq!(ran.code, 48, "{path}: {}", ran.stderr);
        assert_eq!(json(&ran.stderr)["code"], code, "{path}: {}", ran.stderr);
    }
}

#[test]
fn test_unlock_of_a_path_that_is_not_locked_is_refused() {
    let project = repo();
    let ran = ltk(&project, "", &["--format", "json", "unlock", LOCKED]);
    assert_eq!(ran.code, 48, "{}", ran.stdout);
    assert_eq!(
        json(&ran.stderr)["code"],
        "test-locks-not-locked",
        "{}",
        ran.stderr
    );
}

#[test]
fn test_locks_check_passes_when_every_hash_matches_and_when_nothing_is_locked() {
    let project = repo();
    assert_eq!(ltk(&project, "", &["locks", "check"]).code, 0);
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    let ran = ltk(&project, "", &["locks", "check", "--format", "json"]);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    assert_eq!(json(&ran.stdout)["ok"], true, "{}", ran.stdout);
}

#[test]
fn test_locks_check_fails_on_a_shell_edit_of_a_locked_file() {
    let project = repo();
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    let edited = Command::new("sed")
        .args(["-i", "s/2/1/", LOCKED])
        .current_dir(project.path("proj"))
        .isolated(project.path("home"))
        .status()
        .expect("sed runs");
    assert!(edited.success());
    let ran = ltk(&project, "", &["locks", "check", "--format", "json"]);
    assert_eq!(ran.code, 48, "{}", ran.stderr);
    let answer = json(&ran.stdout);
    assert_eq!(answer["ok"], false, "{}", ran.stdout);
    assert_eq!(
        answer["drift"][0]["code"], "test-locks-drift-changed",
        "{}",
        ran.stdout
    );
    assert_eq!(answer["drift"][0]["path"], LOCKED, "{}", ran.stdout);
}

#[test]
fn test_locks_check_fails_on_a_renamed_or_deleted_locked_file() {
    let project = repo();
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    git(&project, &["mv", LOCKED, "crates/x/tests/renamed.test.rs"]);
    let ran = ltk(&project, "", &["locks", "check", "--format", "json"]);
    assert_eq!(ran.code, 48, "{}", ran.stderr);
    assert_eq!(
        json(&ran.stdout)["drift"][0]["code"],
        "test-locks-drift-missing",
        "{}",
        ran.stdout
    );
}

#[test]
fn test_locks_check_finds_the_record_from_a_subdirectory() {
    let project = repo();
    assert_eq!(ltk(&project, "", &["lock", LOCKED]).code, 0);
    assert_eq!(ltk(&project, "crates/x/src", &["locks", "check"]).code, 0);
}
