//! The source on a temporary tree: the nearest config inspected, none
//! found, one that cannot be read.

use std::path::Path;

use file_system::{Fs, Perms, Rooted};
use guard_ports::config::{ConfigSource, RulesSource, Unloaded};

use super::FsConfigSource;

fn at(path: &str) -> std::path::PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

fn tree(files: &[(&str, &str)], cwd: &str) -> Rooted {
    let fs = Rooted::temp_with_cwd(&at(cwd)).expect("a temporary tree");
    fs.create_dir_all(&at(cwd), os::Mode::DIR).expect("cwd");
    for (path, text) in files {
        let path = at(path);
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
    }
    fs
}

#[test]
fn test_the_nearest_config_is_inspected_with_its_path() {
    let fs = tree(
        &[(
            "/w/.ltk.yaml",
            "rules:\n  - id: a\n    match: {command: [git]}\n",
        )],
        "/w/sub",
    );
    let found = FsConfigSource::new(&fs)
        .inspect(None, false)
        .expect("readable")
        .expect("a config");
    assert_eq!(found.path, at("/w/.ltk.yaml").display().to_string());
    assert_eq!(found.inspected.problems.len(), 1);
}

#[test]
fn test_no_config_is_none() {
    let fs = tree(&[], "/w");
    assert!(FsConfigSource::new(&fs)
        .inspect(None, false)
        .expect("fine")
        .is_none());
}

#[test]
fn test_loading_with_no_config_is_the_allow_all_with_its_note() {
    let fs = tree(&[], "/w");
    let loaded = FsConfigSource::new(&fs).load(None, false).expect("loads");
    assert_eq!(loaded.path, None);
    assert_eq!(loaded.config, command_rules::Config::empty());
    assert_eq!(
        loaded.note.expect("a note").code(),
        "rules-config-no-config"
    );
}

#[test]
fn test_loading_reads_the_nearest_or_the_named_config() {
    let fs = tree(
        &[
            (
                "/w/.ltk.yaml",
                "rules:\n  - id: a\n    message: no\n    match: {command: [ls]}\n",
            ),
            ("/w/other.yaml", "rules: []\n"),
        ],
        "/w/sub",
    );
    let source = FsConfigSource::new(&fs);
    let nearest = source.load(None, false).expect("loads");
    assert_eq!(nearest.config.rules.len(), 1);
    assert!(nearest.note.is_none());
    let named = source
        .load(Some(&at("/w/other.yaml").display().to_string()), false)
        .expect("loads");
    assert_eq!(named.config.rules.len(), 0);
    assert_eq!(named.path, Some(at("/w/other.yaml").display().to_string()));
}

#[test]
fn test_a_config_that_is_refused_is_declined_and_one_that_is_missing_fails() {
    let fs = tree(&[("/w/.ltk.yaml", "schema_version: 9\n")], "/w");
    let source = FsConfigSource::new(&fs);
    assert!(matches!(
        source.load(None, false),
        Err(Unloaded::Declined(_))
    ));
    let missing = at("/w/none.yaml").display().to_string();
    assert!(matches!(
        source.load(Some(&missing), false),
        Err(Unloaded::Failed(_))
    ));
}

#[test]
fn test_a_relative_config_is_reported_by_its_absolute_canonical_path() {
    let fs = tree(
        &[
            ("/w/sub/x.yaml", "rules: []\n"),
            ("/w/.ltk.yaml", "rules: []\n"),
        ],
        "/w/sub",
    );
    let source = FsConfigSource::new(&fs);
    let wanted = fs
        .canonicalize(&at("/w/sub/x.yaml"))
        .expect("the file is there")
        .display()
        .to_string();
    let inspected = source
        .inspect(Some("x.yaml"), false)
        .expect("reads")
        .expect("a config");
    assert_eq!(inspected.path, wanted);
    let loaded = source.load(Some("../sub/x.yaml"), false).expect("loads");
    assert_eq!(loaded.path, Some(wanted));
    // The one found by the search is absolute too.
    let found = source
        .inspect(None, false)
        .expect("reads")
        .expect("a config");
    assert!(Path::new(&found.path).is_absolute(), "{}", found.path);
}
