//! The test lock's rules, held to what the owner approved: what a lock
//! file records, what may be locked, which edits are refused, and what
//! counts as drift.

use super::*;

fn entry(path: &str, content: &[u8], commit: &str) -> Entry {
    Entry {
        path: path.to_string(),
        hash: hash(content),
        commit: commit.to_string(),
    }
}

#[test]
fn test_hash_is_the_same_for_the_same_bytes_and_differs_for_other_bytes() {
    assert_eq!(hash(b"assert_eq!(1, 1)"), hash(b"assert_eq!(1, 1)"));
    assert_ne!(hash(b"assert_eq!(1, 1)"), hash(b"assert_eq!(1, 2)"));
    assert!(hash(b"x").starts_with("sha256:"), "{}", hash(b"x"));
}

#[test]
fn test_lock_file_round_trips_through_render_and_parse() {
    let mut file = LockFile::default();
    file.lock(entry("tests/b.test.rs", b"b", "def5678"));
    file.lock(entry("a/\"quoted\".feature", b"a", "abc1234"));
    let text = file.render();
    assert_eq!(LockFile::parse(&text), Ok(file.clone()), "{text}");
    let paths: Vec<&str> = file.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["a/\"quoted\".feature", "tests/b.test.rs"]);
}

#[test]
fn test_locking_a_path_again_replaces_its_entry() {
    let mut file = LockFile::default();
    file.lock(entry("t.test.rs", b"one", "c1"));
    file.lock(entry("t.test.rs", b"two", "c2"));
    assert_eq!(file.entries().len(), 1);
    assert_eq!(
        file.find("t.test.rs").map(|e| e.commit.as_str()),
        Some("c2")
    );
}

#[test]
fn test_unlock_removes_the_entry_and_says_whether_there_was_one() {
    let mut file = LockFile::default();
    file.lock(entry("t.test.rs", b"one", "c1"));
    assert!(file.unlock("t.test.rs"));
    assert!(file.find("t.test.rs").is_none());
    assert!(!file.unlock("t.test.rs"));
}

#[test]
fn test_parse_refuses_text_that_is_no_lock_record() {
    for text in [
        "- a\n- b\n",
        "locks: 3\n",
        "locks: [{path: x}]\n",
        "stray: 1\n",
    ] {
        assert!(
            matches!(LockFile::parse(text), Err(Finding::FileInvalid { .. })),
            "{text}"
        );
    }
}

#[test]
fn test_parse_reads_an_empty_file_as_no_locks() {
    assert_eq!(LockFile::parse(""), Ok(LockFile::default()));
}

#[test]
fn test_check_lockable_accepts_the_test_file_shapes() {
    for path in [
        "src/lib.test.rs",
        "crates/x/tests/it.rs",
        "tests/deep/er/it.rs",
        "features/x.feature",
        "src/gherkin_onboarding.rs",
        "pkg/thing_test.go",
        "pkg/test_thing.py",
        "web/thing.test.ts",
    ] {
        assert_eq!(check_lockable(path, b"fn a() {}"), Ok(()), "{path}");
    }
}

#[test]
fn test_check_lockable_refuses_a_production_file() {
    assert_eq!(
        check_lockable("src/x.rs", b"pub fn x() {}"),
        Err(Finding::NotATestFile {
            path: "src/x.rs".to_string()
        })
    );
}

#[test]
fn test_check_lockable_refuses_a_production_file_with_an_inline_test_module() {
    let source = b"pub fn x() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n";
    assert_eq!(
        check_lockable("src/x.rs", source),
        Err(Finding::InlineTestModule {
            path: "src/x.rs".to_string()
        })
    );
}

#[test]
fn test_relative_resolves_absolute_and_relative_edit_paths_under_the_root() {
    assert_eq!(
        relative("/p", "/p", "/p/tests/a.test.rs").as_deref(),
        Some("tests/a.test.rs")
    );
    assert_eq!(
        relative("/p", "/p/crates/x", "../../tests/./a.test.rs").as_deref(),
        Some("tests/a.test.rs")
    );
    assert_eq!(
        relative("/p", "/p", "tests/a.test.rs").as_deref(),
        Some("tests/a.test.rs")
    );
}

#[test]
fn test_relative_is_none_outside_the_root() {
    assert_eq!(relative("/p", "/p", "/q/tests/a.test.rs"), None);
    assert_eq!(relative("/p", "/p", "../q/a.test.rs"), None);
    assert_eq!(relative("/p", "/p", "/pq/a.test.rs"), None);
}

#[test]
fn test_refuses_a_locked_path_with_its_commit_and_allows_a_sibling() {
    let mut file = LockFile::default();
    file.lock(entry("tests/a.test.rs", b"a", "abc1234"));
    assert_eq!(
        file.refuses("tests/a.test.rs", "ltk"),
        Some(Finding::Locked {
            path: "tests/a.test.rs".to_string(),
            commit: "abc1234".to_string(),
            program: "ltk".to_string()
        })
    );
    assert_eq!(file.refuses("tests/b.test.rs", "ltk"), None);
}

#[test]
fn test_refuses_the_lock_record_even_when_it_holds_no_entries() {
    assert_eq!(
        LockFile::default().refuses(".ltk/locks.yaml", "ltk"),
        Some(Finding::RecordProtected {
            path: ".ltk/locks.yaml".to_string(),
            program: "ltk".to_string()
        })
    );
}

#[test]
fn test_refuses_the_rules_only_once_the_project_holds_a_lock() {
    assert_eq!(LockFile::default().refuses(".ltk/config.yaml", "ltk"), None);
    let mut file = LockFile::default();
    file.lock(entry("t.test.rs", b"a", "c"));
    for path in [".ltk/config.yaml", ".ltk.yaml"] {
        assert_eq!(
            file.refuses(path, "ltk"),
            Some(Finding::ConfigProtected {
                path: path.to_string()
            }),
            "{path}"
        );
    }
}

#[test]
fn test_drift_reports_changed_and_missing_files_and_not_matching_ones() {
    let mut file = LockFile::default();
    file.lock(entry("same.test.rs", b"same", "c"));
    file.lock(entry("edited.test.rs", b"before", "c"));
    file.lock(entry("gone.test.rs", b"gone", "c"));
    let read = |path: &str| match path {
        "same.test.rs" => Some(b"same".to_vec()),
        "edited.test.rs" => Some(b"after".to_vec()),
        _ => None,
    };
    assert_eq!(
        file.drift(&read),
        vec![
            Finding::Changed {
                path: "edited.test.rs".to_string()
            },
            Finding::Missing {
                path: "gone.test.rs".to_string()
            },
        ]
    );
}
