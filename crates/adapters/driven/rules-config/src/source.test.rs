//! The source on a temporary tree: the nearest config inspected, none
//! found, one that cannot be read.

use std::path::Path;

use file_system::{Fs, Perms, Rooted};
use guard_ports::config::ConfigSource;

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
        .inspect()
        .expect("readable")
        .expect("a config");
    assert_eq!(found.path, at("/w/.ltk.yaml").display().to_string());
    assert_eq!(found.inspected.problems.len(), 1);
}

#[test]
fn test_no_config_is_none() {
    let fs = tree(&[], "/w");
    assert!(FsConfigSource::new(&fs).inspect().expect("fine").is_none());
}
