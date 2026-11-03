//! Why the submodule paths could not be found out.

use std::fmt;
use std::io;

use angzarr_diagnostic::{code, Arg, Diagnostic};

/// The submodule paths could not be found out (where "none" would be a
/// guess).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LookupError {
    /// The lookup was given no start directory.
    NoStart,
    /// A `.gitmodules` exists and could not be read: its path, the
    /// system's account, and its kind.
    Unreadable {
        path: String,
        detail: String,
        cause: io::ErrorKind,
    },
    /// A `.git` could not be looked at.
    Unstatable {
        path: String,
        detail: String,
        cause: io::ErrorKind,
    },
    /// A `.git` file could not be read.
    GitUnreadable {
        path: String,
        detail: String,
        cause: io::ErrorKind,
    },
    /// A `.git` that is neither a directory nor a gitfile: where the
    /// repository ends cannot be told.
    NotARepository { path: String },
}

impl fmt::Display for LookupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        angzarr_diagnostic::display(self, f)
    }
}

impl std::error::Error for LookupError {}

impl Diagnostic for LookupError {
    fn code(&self) -> &str {
        match self {
            LookupError::NoStart => code!("no-start"),
            LookupError::Unreadable { .. } => code!("unreadable"),
            LookupError::Unstatable { .. } => code!("unstatable"),
            LookupError::GitUnreadable { .. } => code!("git-unreadable"),
            LookupError::NotARepository { .. } => code!("not-a-repository"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            LookupError::NoStart => Vec::new(),
            LookupError::Unreadable { path, detail, .. }
            | LookupError::Unstatable { path, detail, .. }
            | LookupError::GitUnreadable { path, detail, .. } => vec![
                ("path", Arg::Str(path.clone())),
                ("ext_err_txt", Arg::Str(detail.clone())),
            ],
            LookupError::NotARepository { path } => vec![("path", Arg::Str(path.clone()))],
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
        Box::new(LookupError::NoStart),
        Box::new(LookupError::Unreadable {
            path: s("/repo/.gitmodules"),
            detail: s("permission denied"),
            cause: io::ErrorKind::PermissionDenied,
        }),
        Box::new(LookupError::Unstatable {
            path: s("/repo/.git"),
            detail: s("permission denied"),
            cause: io::ErrorKind::PermissionDenied,
        }),
        Box::new(LookupError::GitUnreadable {
            path: s("/repo/.git"),
            detail: s("permission denied"),
            cause: io::ErrorKind::PermissionDenied,
        }),
        Box::new(LookupError::NotARepository {
            path: s("/repo/.git"),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
