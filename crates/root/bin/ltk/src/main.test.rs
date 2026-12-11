//! Acceptance: the real `ltk` binary, run as a separate process the way
//! ctxloom runs it.
//!
//! The tests live beside the code (no `tests/` directory), where cargo
//! does not build the binary for them; so the first test to need it builds
//! it, once, with the cargo running these tests, into the same target
//! directory and profile.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

/// The `ltk` binary, built once per test run.
fn binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        // This test executable is <target>/<profile>/deps/ltk-<hash>.
        let exe = std::env::current_exe().expect("the test executable");
        let profile_dir = exe
            .parent()
            .and_then(Path::parent)
            .expect("<target>/<profile>");
        let target_dir = profile_dir.parent().expect("<target>");
        let mut build = Command::new(env!("CARGO"));
        build
            .args(["build", "--quiet", "--package", env!("CARGO_PKG_NAME")])
            .args(["--bin", env!("CARGO_PKG_NAME")])
            .arg("--manifest-path")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"))
            .env("CARGO_TARGET_DIR", target_dir);
        if profile_dir.file_name().is_some_and(|p| p == "release") {
            build.arg("--release");
        }
        let status = build.status().expect("cargo runs");
        assert!(status.success(), "building ltk failed");
        profile_dir.join(os::host().flavor().program_file(env!("CARGO_PKG_NAME")))
    })
}

/// A process with nothing of this one's environment but what the host
/// needs to run one at all ([`os::Flavor::startup_vars`]) and its home, in
/// the variable the host reads it from (HOME; USERPROFILE on Windows).
pub(crate) trait Isolated {
    fn isolated(&mut self, home: impl AsRef<std::ffi::OsStr>) -> &mut Self;
}

impl Isolated for Command {
    fn isolated(&mut self, home: impl AsRef<std::ffi::OsStr>) -> &mut Command {
        let flavor = os::host().flavor();
        self.env_clear();
        for name in flavor.startup_vars() {
            if let Some(value) = std::env::var_os(name) {
                self.env(name, value);
            }
        }
        self.env(flavor.home_var(), home)
    }
}

/// A new temporary directory on the real filesystem, for a process the
/// tests run to work in, removed with everything in it when dropped. A
/// `Rooted` owns it.
pub(crate) struct Temp(file_system::Rooted);

impl Temp {
    pub(crate) fn new() -> Temp {
        Temp(file_system::Rooted::temp().unwrap())
    }

    /// The directory, canonical.
    pub(crate) fn path(&self) -> &Path {
        self.0.root()
    }
}

/// What the tests read back from the real filesystem, through the seam.
pub(crate) mod disk {
    use std::io;
    use std::path::{Path, PathBuf};

    /// The paths of the directory's entries.
    pub(crate) fn read_dir(path: impl AsRef<Path>) -> io::Result<Vec<PathBuf>> {
        let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR")))?;
        let dir = path.as_ref();
        Ok(file_system::Fs::read_dir(&fs, dir)?
            .into_iter()
            .map(|entry| dir.join(entry.name))
            .collect())
    }
}

/// What a run of the binary gave.
pub(crate) struct Ran {
    pub(crate) ok: bool,
    /// The exit code; -1 when a signal ended the process.
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Ran {
    pub(crate) fn of(output: Output) -> Ran {
        Ran {
            ok: output.status.success(),
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

/// `ltk args`, run in `home`, which is its HOME too, with nothing else of
/// this process's environment but what a process needs to start.
pub(crate) fn run_in(home: &Path, args: &[&str]) -> Ran {
    let output = Command::new(binary())
        .args(args)
        .current_dir(home)
        .isolated(home)
        .output()
        .expect("ltk runs");
    Ran::of(output)
}

#[test]
fn test_every_diagnostic_of_every_crate_renders_from_the_binarys_catalog() {
    let catalog = super::catalog().expect("every catalog loads, no message twice");
    let samples: Vec<Box<dyn coded_diagnostic::Diagnostic>> = [
        guard_cli::diagnostic_samples(),
        guard_application::diagnostic_samples(),
        denial_log::diagnostic_samples(),
        lock_store::diagnostic_samples(),
        test_locks::diagnostic_samples(),
        guard_ports::diagnostic_samples(),
        presentation::diagnostic_samples(),
        command_rules::diagnostic_samples(),
        rules_config::diagnostic_samples(),
        guard_application::diagnostic_samples(),
        cmd_frontend::diagnostic_samples(),
        pwsh_frontend::diagnostic_samples(),
        posix_frontend::diagnostic_samples(),
        hook_opencode::diagnostic_samples(),
    ]
    .into_iter()
    .flatten()
    .collect();
    for sample in &samples {
        assert!(
            catalog.render(&**sample).is_ok(),
            "{}: {:?}",
            sample.code(),
            catalog.render(&**sample)
        );
    }
}

#[path = "check.test.rs"]
mod check;
#[path = "companion.test.rs"]
mod companion;
#[path = "config.test.rs"]
mod config;
#[path = "denials.test.rs"]
mod denials;
#[path = "evaluate.test.rs"]
mod evaluate;
#[path = "lock_verbs.test.rs"]
mod lock_verbs;
#[path = "locks.test.rs"]
mod locks;
#[path = "manage.test.rs"]
mod manage;
#[path = "opencode.test.rs"]
mod opencode;
#[path = "status.test.rs"]
mod status;
#[path = "worktree.test.rs"]
mod worktree;
