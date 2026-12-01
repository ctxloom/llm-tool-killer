//! Acceptance: `ltk manage install|uninstall` as the real binary runs, held
//! to Go ltk 0.7's recorded answers (claude-settings' fixtures/go/
//! manage.jsonl, recorded by scripts/go-ltk-manage-fixtures.py): each case's
//! exit code, stdout, stderr and the files it leaves, but what
//! fixtures/divergences.yaml lists under `manage`.
//!
//! Every run is in a temporary directory of its own: the project is its
//! `proj`, HOME is its `home`, and the environment is cleared, so no
//! settings file, rules file or lock of this machine's is read or written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use file_system::{Fs, Kind, Perms};
use guard_cli::parity::manage_divergences;
use serde::Deserialize;

use super::{binary, run_in, Isolated, Ran, Temp};

/// One recorded case.
#[derive(Deserialize, Debug)]
struct Case {
    name: String,
    steps: Vec<Vec<String>>,
    files: BTreeMap<String, String>,
    dirs: Vec<String>,
    modes: BTreeMap<String, u32>,
    results: Vec<Recorded>,
    after: After,
}

#[derive(Deserialize, Debug, PartialEq)]
struct Recorded {
    exit: i32,
    stdout: String,
    stderr: String,
}

/// The files and directories a case leaves, under its directory.
#[derive(Deserialize, Debug, PartialEq, Default)]
struct After {
    files: BTreeMap<String, Left>,
    dirs: Vec<String>,
}

#[derive(Deserialize, Debug, PartialEq, Clone)]
struct Left {
    text: Option<String>,
    mode: Option<u32>,
}

fn cases() -> Vec<Case> {
    include_str!("../../../../adapters/driven/claude-settings/fixtures/go/manage.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect()
}

/// The real filesystem, through the seam, rooted at `dir`.
fn disk(dir: &Path) -> file_system::Os {
    file_system::Os::new(os::host(), dir).expect("a directory")
}

/// Lay out the case's files, directories and modes under `work`: a path
/// under `home` is the case directory's, any other the project's.
fn lay_out(work: &Path, case: &Case) {
    let fs = disk(work);
    let place = |rel: &str| {
        if rel.starts_with("home") {
            work.join(rel)
        } else {
            work.join("proj").join(rel)
        }
    };
    for dir in &case.dirs {
        fs.create_dir_all(&place(dir), os::Mode::DIR)
            .expect("a directory");
    }
    for (rel, text) in &case.files {
        let path = place(rel);
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
    }
    for (rel, mode) in &case.modes {
        fs.set_permissions(&place(rel), os::Mode::from_bits(*mode))
            .expect("a mode");
    }
}

/// What is under `work` now, but Go's settings lock (which this port does
/// not take yet: `home/.ctxloom`), the directory named `{dir}` in the text
/// as Go's recording names it.
fn left(work: &Path) -> After {
    let work_name = work.to_string_lossy().replace('\\', "/");
    let fs = disk(work);
    let mut after = After::default();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        for entry in fs.read_dir(&work.join(&dir)).expect("a directory") {
            let rel = dir.join(&entry.name);
            let shown = rel.to_string_lossy().replace('\\', "/");
            if shown.starts_with("home/.ctxloom") {
                continue;
            }
            let meta = fs.metadata(&work.join(&rel)).expect("a file");
            if meta.kind == Kind::Dir {
                after.dirs.push(shown);
                pending.push(rel);
            } else {
                let bytes = fs.read(&work.join(&rel)).expect("bytes");
                after.files.insert(
                    shown,
                    Left {
                        text: String::from_utf8(bytes)
                            .ok()
                            .map(|text| text.replace(&work_name, "{dir}")),
                        mode: meta.mode.map(|m| m.bits()),
                    },
                );
            }
        }
    }
    after.dirs.sort();
    after
}

/// What Go's run left, but its settings lock.
fn without_lock(after: &After) -> After {
    let lock = |rel: &String| rel.starts_with("home/.ctxloom");
    After {
        files: after
            .files
            .iter()
            .filter(|(rel, _)| !lock(rel))
            .map(|(rel, left)| (rel.clone(), left.clone()))
            .collect(),
        dirs: after
            .dirs
            .iter()
            .filter(|rel| !lock(rel))
            .cloned()
            .collect(),
    }
}

/// `ltk args` in `work/proj`, HOME `work/home`, with nothing else of this
/// process's environment.
fn run_step(work: &Path, args: &[String]) -> Ran {
    let shown = work.to_string_lossy().into_owned();
    let output = Command::new(binary())
        .args(args.iter().map(|a| a.replace("{dir}", &shown)))
        .current_dir(work.join("proj"))
        .isolated(work.join("home"))
        .output()
        .expect("ltk runs");
    Ran::of(output)
}

/// What `case` gave: each step's answer and what was left.
fn answers(case: &Case) -> (Vec<Recorded>, After) {
    let temp = Temp::new();
    let work = temp.path().to_path_buf();
    let fs = disk(&work);
    fs.create_dir_all(&work.join("proj"), os::Mode::DIR)
        .expect("proj");
    fs.create_dir_all(&work.join("home"), os::Mode::DIR)
        .expect("home");
    lay_out(&work, case);
    let shown = work.to_string_lossy().replace('\\', "/");
    let ours = case
        .steps
        .iter()
        .map(|args| {
            let ran = run_step(&work, args);
            Recorded {
                exit: ran.code,
                stdout: ran.stdout.replace(&shown, "{dir}"),
                stderr: ran.stderr.replace(&shown, "{dir}"),
            }
        })
        .collect();
    (ours, left(&work))
}

// Each recorded case answers as Go's does, its files left as Go leaves
// them, but the cases fixtures/divergences.yaml lists, each of which does
// not (and one that no longer differs is stale).
#[test]
fn test_every_recorded_manage_case_answers_as_go_does_but_the_divergences() {
    let cases = cases();
    assert!(cases.len() > 250, "the recorded cases are there");
    let mut wrong = Vec::new();
    for case in &cases {
        let (ours, left) = answers(case);
        let go: Vec<&Recorded> = case.results.iter().collect();
        let same = ours.iter().collect::<Vec<_>>() == go && left == without_lock(&case.after);
        let listed = !manage_divergences(&case.name).is_empty();
        match (same, listed) {
            (false, false) => {
                wrong.push(format!("{}: {}", case.name, difference(case, &ours, &left)))
            }
            (true, true) => wrong.push(format!(
                "{}: listed as a divergence, answers as Go does",
                case.name
            )),
            _ => {}
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

/// Where `ours` and Go's differ, shortly.
fn difference(case: &Case, ours: &[Recorded], left: &After) -> String {
    for (i, (our, go)) in ours.iter().zip(&case.results).enumerate() {
        if our != go {
            return format!("step {i} {:?}: ours {our:?}, Go {go:?}", case.steps[i]);
        }
    }
    format!("files: ours {left:?}, Go {:?}", without_lock(&case.after))
}

// L10: `manage install --print` creates nothing, not a scaffold, not a
// directory and no lock directory, even when HOME is the working directory,
// where the lock directory would land.
#[test]
fn test_print_creates_nothing_with_home_as_the_working_directory() {
    for args in [
        &["manage", "install", "--print", "--engine", "claude-code"][..],
        &[
            "manage",
            "install",
            "--print",
            "--engine",
            "claude-code",
            "--config",
            "",
        ],
        &[
            "manage",
            "install",
            "--print",
            "--engine",
            "claude-code",
            "--global",
        ],
        &[
            "manage",
            "install",
            "--print",
            "--force",
            "--engine",
            "claude-code",
        ],
        &["manage", "uninstall", "--print", "--engine", "claude-code"],
        &[
            "manage",
            "uninstall",
            "--print",
            "--engine",
            "claude-code",
            "--global",
        ],
    ] {
        let temp = Temp::new();
        let fs = disk(temp.path());
        fs.create_dir_all(&temp.path().join(".claude"), os::Mode::DIR)
            .expect("a directory");
        let before = left_in(temp.path());
        let ran = run_in(temp.path(), args);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        assert_eq!(
            left_in(temp.path()),
            before,
            "{args:?}: it created something"
        );
    }
}

/// Everything under `dir`, with each file's bytes.
fn left_in(dir: &Path) -> After {
    let mut after = left(dir);
    after.dirs.sort();
    after
}

// A real install, run where HOME is the working directory too, puts the hook
// where the flags say and nowhere else.
#[test]
fn test_install_with_home_as_the_working_directory_writes_only_what_it_says() {
    let temp = Temp::new();
    let fs = disk(temp.path());
    fs.create_dir_all(&temp.path().join(".claude"), os::Mode::DIR)
        .expect("a directory");
    let ran = run_in(
        temp.path(),
        &["manage", "install", "--engine", "claude-code", "--global"],
    );
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let after = left_in(temp.path());
    let files: Vec<&str> = after.files.keys().map(String::as_str).collect();
    assert_eq!(files, [".claude/settings.json", ".ltk/config.yaml"]);
}

// The tests never touch this machine's own settings: the account's
// ~/.claude/settings.json is the same before and after every case of this
// module (the cases run with a HOME of their own).
#[test]
fn test_the_accounts_own_settings_are_untouched() {
    let own = os::host()
        .user_home()
        .map(|home| home.join(".claude/settings.json"));
    let Ok(own) = own else {
        return;
    };
    let read = || {
        let fs = disk(own.parent().and_then(Path::parent).expect("a home"));
        fs.metadata(&own).ok().map(|meta| {
            (
                fs.read(&own).expect("bytes"),
                meta.modified,
                meta.mode.map(|m| m.bits()),
            )
        })
    };
    let before = read();
    let temp = Temp::new();
    let fs = disk(temp.path());
    fs.create_dir_all(&temp.path().join("proj/.claude"), os::Mode::DIR)
        .expect("proj");
    fs.create_dir_all(&temp.path().join("home"), os::Mode::DIR)
        .expect("home");
    for args in ["install", "uninstall"] {
        let ran = run_step(
            temp.path(),
            &["manage", args, "--engine", "claude-code", "--global"].map(String::from),
        );
        assert_eq!(ran.code, 0, "{}", ran.stderr);
    }
    assert_eq!(read(), before);
}
