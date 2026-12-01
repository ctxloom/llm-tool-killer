//! The log on a temporary tree: lines appended in order, the directory made,
//! a log that cannot be written or read refused with the diagnostic.

use std::path::{Path, PathBuf};

use file_system::{Fs, Perms, Rooted};
use guard_ports::DenialLog;

use super::{diagnostic_samples, FsDenialLog};

fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

fn tree() -> Rooted {
    let fs = Rooted::temp_with_cwd(&at("/w")).expect("a tree");
    fs.create_dir_all(&at("/w"), os::Mode::DIR)
        .expect("a directory");
    fs
}

#[test]
fn test_each_line_is_appended_in_order_and_the_directory_is_made() {
    let fs = tree();
    let log = FsDenialLog::new(&fs);
    let path = at("/w/.ltk/denials.jsonl");
    assert_eq!(log.read(&path).unwrap(), None);
    log.append(&path, r#"{"a":1}"#).unwrap();
    log.append(&path, r#"{"a":2}"#).unwrap();
    assert_eq!(
        log.read(&path).unwrap().as_deref(),
        Some("{\"a\":1}\n{\"a\":2}\n")
    );
    assert_eq!(fs.read_to_string(&path).unwrap(), "{\"a\":1}\n{\"a\":2}\n");
}

#[test]
fn test_an_existing_log_is_appended_to_not_replaced() {
    let fs = tree();
    let path = at("/w/.ltk/denials.jsonl");
    fs.create_dir_all(&at("/w/.ltk"), os::Mode::DIR).unwrap();
    fs.write_atomic(&path, b"old\n", Perms::Exact(os::Mode::FILE))
        .unwrap();
    FsDenialLog::new(&fs).append(&path, "new").unwrap();
    assert_eq!(fs.read_to_string(&path).unwrap(), "old\nnew\n");
}

// A log that cannot be written is refused with the diagnostic naming it; a
// directory where the log should be, and a file where its directory should be.
#[test]
fn test_a_log_that_cannot_be_written_is_refused_naming_it() {
    let fs = tree();
    let log = FsDenialLog::new(&fs);
    let path = at("/w/.ltk/denials.jsonl");
    fs.create_dir_all(&path, os::Mode::DIR).unwrap();
    let why = log.append(&path, "x").expect_err("refused");
    assert_eq!(why.code(), "denial-log-append-failed");
    let fs = tree();
    fs.write_atomic(&at("/w/.ltk"), b"a file", Perms::Exact(os::Mode::FILE))
        .unwrap();
    let why = FsDenialLog::new(&fs)
        .append(&at("/w/.ltk/denials.jsonl"), "x")
        .expect_err("refused");
    assert_eq!(why.code(), "denial-log-append-failed");
}

#[test]
fn test_a_log_that_cannot_be_read_is_refused_naming_it() {
    let fs = tree();
    let path = at("/w/.ltk/denials.jsonl");
    fs.create_dir_all(&path, os::Mode::DIR).unwrap();
    let why = FsDenialLog::new(&fs).read(&path).expect_err("refused");
    assert_eq!(why.code(), "denial-log-read-failed");
}

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}
