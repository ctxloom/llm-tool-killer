//! The test lock's findings: why an edit is refused, why a path cannot be
//! locked, and what drifted.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// What the test lock found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Finding {
    /// An edit of a locked file.
    Locked {
        path: String,
        commit: String,
        program: String,
    },
    /// An edit of the lock record itself.
    RecordProtected { path: String, program: String },
    /// An edit of the rules that guard a project that holds locks.
    ConfigProtected { path: String },
    /// A shell command that would remove a lock, which is the owner's.
    UnlockRefused { program: String },
    /// A lock verb named nothing to lock.
    NothingToLock,
    /// No project (a directory with `.ltk`) holds the working directory.
    NoProject,
    /// A path outside the project.
    OutsideProject { path: String },
    /// A path to lock that is not a file.
    NoSuchFile { path: String },
    /// A path to unlock that no lock holds.
    NotLocked { path: String },
    /// A path no lock may hold.
    NotATestFile { path: String },
    /// A production file with tests inline.
    InlineTestModule { path: String },
    /// A lock file that is no lock record.
    FileInvalid { detail: String },
    /// A locked file whose content is not what was locked.
    Changed { path: String },
    /// A locked file that is gone.
    Missing { path: String },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Finding {
    fn code(&self) -> &str {
        match self {
            Finding::Locked { .. } => code!("edit-locked"),
            Finding::RecordProtected { .. } => code!("record-protected"),
            Finding::ConfigProtected { .. } => code!("config-protected"),
            Finding::UnlockRefused { .. } => code!("unlock-refused"),
            Finding::NothingToLock => code!("nothing-to-lock"),
            Finding::NoProject => code!("no-project"),
            Finding::OutsideProject { .. } => code!("outside-project"),
            Finding::NoSuchFile { .. } => code!("no-such-file"),
            Finding::NotLocked { .. } => code!("not-locked"),
            Finding::NotATestFile { .. } => code!("not-a-test-file"),
            Finding::InlineTestModule { .. } => code!("inline-test-module"),
            Finding::FileInvalid { .. } => code!("file-invalid"),
            Finding::Changed { .. } => code!("drift-changed"),
            Finding::Missing { .. } => code!("drift-missing"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let s = |v: &String| Arg::Str(v.clone());
        match self {
            Finding::Locked {
                path,
                commit,
                program,
            } => vec![
                ("path", s(path)),
                ("commit", s(commit)),
                ("program", s(program)),
            ],
            Finding::RecordProtected { path, program } => {
                vec![("path", s(path)), ("program", s(program))]
            }
            Finding::ConfigProtected { path }
            | Finding::NotATestFile { path }
            | Finding::InlineTestModule { path }
            | Finding::OutsideProject { path }
            | Finding::NoSuchFile { path }
            | Finding::NotLocked { path }
            | Finding::Changed { path }
            | Finding::Missing { path } => vec![("path", s(path))],
            Finding::UnlockRefused { program } => vec![("program", s(program))],
            Finding::NothingToLock | Finding::NoProject => Vec::new(),
            Finding::FileInvalid { detail } => vec![("detail", s(detail))],
        }
    }
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let s = |v: &str| v.to_string();
    vec![
        Box::new(Finding::Locked {
            path: s("tests/a.test.rs"),
            commit: s("abc1234"),
            program: s("ltk"),
        }),
        Box::new(Finding::RecordProtected {
            path: s(".ltk/locks.yaml"),
            program: s("ltk"),
        }),
        Box::new(Finding::ConfigProtected {
            path: s(".ltk/config.yaml"),
        }),
        Box::new(Finding::UnlockRefused { program: s("ltk") }),
        Box::new(Finding::NothingToLock),
        Box::new(Finding::NoProject),
        Box::new(Finding::OutsideProject {
            path: s("../a.test.rs"),
        }),
        Box::new(Finding::NoSuchFile {
            path: s("tests/a.test.rs"),
        }),
        Box::new(Finding::NotLocked {
            path: s("tests/a.test.rs"),
        }),
        Box::new(Finding::NotATestFile {
            path: s("src/a.rs"),
        }),
        Box::new(Finding::InlineTestModule {
            path: s("src/a.rs"),
        }),
        Box::new(Finding::FileInvalid {
            detail: s("not a mapping"),
        }),
        Box::new(Finding::Changed {
            path: s("tests/a.test.rs"),
        }),
        Box::new(Finding::Missing {
            path: s("tests/a.test.rs"),
        }),
    ]
}
