//! .gitmodules found and read, Go's scm tests ported one for one
//! (submodules_test.go, submodules_parse_test.go,
//! submodules_silentnoop_test.go) over temporary trees; then every
//! .gitmodules case of fixtures/gitmodules read as Go reads it
//! (fixtures/go/gitmodules.jsonl, from Go's own scm package by
//! scripts/go-ltk-fixtures.sh).

use std::path::{Path, PathBuf};

use file_system::{Fs, Perms, Rooted};

use super::{parse, submodule_paths, LookupError};

/// `path` (written `/a/b`) at the host's filesystem top.
fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

/// A temporary tree holding `files` (paths with their text) and the
/// directories `dirs`.
fn tree(files: &[(&str, &str)], dirs: &[&str]) -> Rooted {
    let fs = Rooted::temp_with_cwd(&at("/")).expect("a temporary tree");
    for dir in dirs {
        fs.create_dir_all(&at(dir), os::Mode::DIR)
            .expect("a directory");
    }
    for (path, text) in files {
        let path = at(path);
        if let Some(parent) = path.parent() {
            fs.create_dir_all(parent, os::Mode::DIR)
                .expect("a directory");
        }
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
    }
    fs
}

fn paths(fs: &Rooted, start: &str) -> Vec<String> {
    submodule_paths(fs, &at(start)).unwrap_or_else(|e| panic!("{start}: {e:?}"))
}

/// Go's gitmodules fixture.
const GITMODULES: &str = "[submodule \"libs/foo\"]\n\tpath = libs/foo\n\turl = https://example.com/foo.git\n[submodule \"vendor/bar\"]\n\tpath = vendor/bar\n\tbranch = main\n";

const ONE: &str = "[submodule \"x\"]\n\tpath = x\n";

#[test]
fn test_the_path_keys_are_read_and_the_rest_ignored() {
    let fs = tree(&[("/repo/.gitmodules", GITMODULES)], &[]);
    assert_eq!(paths(&fs, "/repo"), ["libs/foo", "vendor/bar"]);
}

#[test]
fn test_the_lookup_walks_up_to_the_root() {
    let fs = tree(&[("/repo/.gitmodules", ONE)], &["/repo/a/b/c"]);
    assert_eq!(paths(&fs, "/repo/a/b/c"), ["x"]);
}

#[test]
fn test_the_walk_stops_at_the_repository_root() {
    let fs = tree(
        &[
            ("/outer/.gitmodules", ONE),
            (
                "/outer/gitfile/.git",
                "gitdir: /outer/.git/modules/gitfile\n",
            ),
        ],
        &[
            "/outer/.git",
            "/outer/inner/.git",
            "/outer/inner/src",
            "/outer/a/b",
        ],
    );
    // An inner repository with a .git directory.
    assert_eq!(paths(&fs, "/outer/inner/src"), [] as [&str; 0]);
    // An inner one with a gitfile.
    assert_eq!(paths(&fs, "/outer/gitfile"), [] as [&str; 0]);
    // The repository's own .gitmodules is read before its .git stops the
    // walk.
    assert_eq!(paths(&fs, "/outer/a/b"), ["x"]);
}

#[test]
fn test_no_gitmodules_anywhere_is_no_submodules() {
    let fs = tree(&[], &["/repo"]);
    assert_eq!(paths(&fs, "/repo"), [] as [&str; 0]);
}

#[test]
fn test_the_start_is_cleaned_before_the_walk() {
    // Go's filepath.Clean: /outer/inner/../x is /outer/x, whose walk never
    // meets inner's .git.
    let fs = tree(
        &[("/outer/.gitmodules", ONE)],
        &["/outer/.git", "/outer/inner/.git", "/outer/x"],
    );
    assert_eq!(paths(&fs, "/outer/inner/../x"), ["x"]);
    assert_eq!(paths(&fs, "/outer/./x/"), ["x"]);
}

#[test]
fn test_a_relative_start_walks_up_to_the_working_directory() {
    let fs = Rooted::temp_with_cwd(&at("/repo")).expect("a temporary tree");
    fs.create_dir_all(&at("/repo/a/b"), os::Mode::DIR)
        .expect("a directory");
    assert_eq!(
        submodule_paths(&fs, Path::new("a/b")),
        Ok(Vec::<String>::new())
    );
    fs.write_atomic(
        &at("/repo/.gitmodules"),
        ONE.as_bytes(),
        Perms::Exact(os::Mode::FILE),
    )
    .expect("a file");
    assert_eq!(
        submodule_paths(&fs, Path::new("a/b")),
        Ok(vec!["x".to_string()])
    );
    assert_eq!(
        submodule_paths(&fs, Path::new("a/../a/b")),
        Ok(vec!["x".to_string()])
    );
    assert_eq!(
        submodule_paths(&fs, Path::new(".")),
        Ok(vec!["x".to_string()])
    );
}

#[test]
fn test_a_relative_refusal_names_the_path_as_go_joins_it() {
    let fs = Rooted::temp_with_cwd(&at("/repo")).expect("a temporary tree");
    fs.create_dir_all(&at("/repo/.gitmodules"), os::Mode::DIR)
        .expect("a directory");
    for start in [".", "a/.."] {
        match submodule_paths(&fs, Path::new(start)) {
            Err(LookupError::Unreadable { path, .. }) => assert_eq!(path, ".gitmodules", "{start}"),
            other => panic!("{start}: {other:?}"),
        }
    }
}

#[test]
fn test_a_git_that_cannot_be_looked_at_is_an_error() {
    // A .git linked to itself: looking at it fails, and not as absent.
    let fs = tree(&[], &["/repo"]);
    fs.symlink_dir(Path::new(".git"), &at("/repo/.git"))
        .expect("a link");
    match submodule_paths(&fs, &at("/repo")) {
        Err(LookupError::Unstatable { path, cause, .. }) => {
            assert_eq!(path, at("/repo/.git").display().to_string());
            assert_ne!(cause, std::io::ErrorKind::NotFound);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_an_empty_start_is_an_error() {
    let fs = tree(&[("/repo/.gitmodules", ONE)], &[]);
    assert_eq!(paths(&fs, "/repo"), ["x"]);
    for start in ["", "  ", "\t"] {
        assert_eq!(
            submodule_paths(&fs, Path::new(start)),
            Err(LookupError::NoStart),
            "{start:?}"
        );
    }
}

#[test]
fn test_a_stray_git_file_is_no_repository_root() {
    let base = |stray: &str| {
        tree(
            &[("/outer/.gitmodules", ONE), ("/outer/sub/.git", stray)],
            &["/outer/.git"],
        )
    };
    let fs = tree(
        &[("/outer/.gitmodules", ONE)],
        &["/outer/.git", "/outer/sub"],
    );
    assert_eq!(paths(&fs, "/outer/sub"), ["x"]);

    let stray = base("scratch notes, not a repo\n");
    assert_eq!(
        submodule_paths(&stray, &at("/outer/sub")),
        Err(LookupError::NotARepository {
            path: at("/outer/sub/.git").display().to_string()
        })
    );
    let gitfile = base("  gitdir: /outer/.git/modules/sub\n");
    assert_eq!(paths(&gitfile, "/outer/sub"), [] as [&str; 0]);
}

#[test]
fn test_an_unreadable_gitmodules_is_not_an_absent_one() {
    // A .gitmodules that exists and cannot be read: here a directory.
    let fs = tree(&[("/repo/.git", "gitdir: x")], &["/repo/.gitmodules"]);
    match submodule_paths(&fs, &at("/repo")) {
        Err(LookupError::Unreadable { path, cause, .. }) => {
            assert_eq!(path, at("/repo/.gitmodules").display().to_string());
            assert_ne!(cause, std::io::ErrorKind::NotFound);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn test_a_repository_with_no_gitmodules_is_quiet() {
    let fs = tree(&[("/repo/.git/HEAD", "ref: x")], &[]);
    assert_eq!(paths(&fs, "/repo"), [] as [&str; 0]);
}

// submodules_parse_test.go

#[test]
fn test_a_path_key_counts_only_in_a_submodule_section() {
    let doc = "[core]\n\tpath = etc/decoy-core\n[remote \"origin\"]\n\turl = https://example.com/x.git\n\tpath = mirrors/decoy-remote\n[submodule \"libs/foo\"]\n\tpath = libs/foo\n\turl = https://example.com/foo.git\n[SUBMODULE \"vendor/bar\"]\n\tpath = vendor/bar\n";
    assert_eq!(parse(doc), ["libs/foo", "vendor/bar"]);
}

#[test]
fn test_comments_and_quotes_are_decoded() {
    let doc = "[submodule \"a\"]\n\tpath = libs/semi ; a trailing comment\n[submodule \"b\"]\n\tpath = libs/hash # another comment\n[submodule \"c\"]\n\tpath = \"libs/quoted\"\n[submodule \"d\"]\n\tpath = \"libs/with space\"\n[submodule \"e\"]\n\tpath = \"libs/keeps;hash#chars\"\n[submodule \"f\"]\n\tpath = \"libs/esc\\\"quote\"\n";
    assert_eq!(
        parse(doc),
        [
            "libs/semi",
            "libs/hash",
            "libs/quoted",
            "libs/with space",
            "libs/keeps;hash#chars",
            "libs/esc\"quote"
        ]
    );
}

#[test]
fn test_a_comment_only_value_is_no_path() {
    let doc = "[submodule \"a\"]\n\tpath = ; nothing here\n[submodule \"b\"]\n\tpath = libs/real\n";
    assert_eq!(parse(doc), ["libs/real"]);
}

#[test]
fn test_a_key_may_share_its_sections_header_line() {
    let doc = "[submodule \"libs/foo\"] path = libs/foo\n[core] path = etc/decoy\n";
    assert_eq!(parse(doc), ["libs/foo"]);
}

#[derive(serde::Deserialize)]
struct GoReading {
    name: String,
    paths: Vec<String>,
}

#[test]
fn test_every_gitmodules_case_reads_as_gos() {
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("the crate dir");
    let mut read = 0;
    for line in include_str!("../fixtures/go/gitmodules.jsonl").lines() {
        let go: GoReading = serde_json::from_str(line).expect("a recorded reading");
        let text = fs
            .read_to_string(&PathBuf::from(format!(
                "fixtures/gitmodules/{}.gitmodules",
                go.name
            )))
            .unwrap_or_else(|e| panic!("{}: {e}", go.name));
        assert_eq!(parse(&text), go.paths, "{}", go.name);
        // And found where it lies.
        let tree = tree(&[("/repo/.gitmodules", &text)], &["/repo/.git"]);
        assert_eq!(paths(&tree, "/repo"), go.paths, "{}", go.name);
        read += 1;
    }
    assert!(read >= 15, "{read} cases");
}
