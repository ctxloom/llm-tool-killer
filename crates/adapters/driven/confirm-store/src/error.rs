//! What goes wrong keeping the overrides. None of it changes a decision: it
//! only means an override may not take effect, and is said on stderr.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// What went wrong keeping the overrides, at `path` (the state file).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// The file could not be read (other than being absent, which is the
    /// ordinary first run).
    Unreadable { path: String, detail: String },
    /// The file does not decode: every live override in it is discarded,
    /// and the next write replaces it.
    Corrupt { path: String, detail: String },
    /// The store could not be written.
    Unwritable { path: String, detail: String },
    /// The lock could not be taken (or there is no working directory to
    /// anchor it): the store is neither read nor written.
    Unlocked { path: String, detail: String },
}

impl fmt::Display for Trouble {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Trouble {
    fn code(&self) -> &str {
        match self {
            Trouble::Unreadable { .. } => code!("unreadable"),
            Trouble::Corrupt { .. } => code!("corrupt"),
            Trouble::Unwritable { .. } => code!("unwritable"),
            Trouble::Unlocked { .. } => code!("unlocked"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let (Trouble::Unreadable { path, detail }
        | Trouble::Corrupt { path, detail }
        | Trouble::Unwritable { path, detail }
        | Trouble::Unlocked { path, detail }) = self;
        vec![
            ("path", Arg::Str(path.clone())),
            ("ext_err_txt", Arg::Str(detail.clone())),
        ]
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
    let at = |detail: &str| (".ltk/state.json".to_string(), detail.to_string());
    vec![
        Box::new({
            let (path, detail) = at("permission denied");
            Trouble::Unreadable { path, detail }
        }),
        Box::new({
            let (path, detail) = at("unexpected end of JSON input");
            Trouble::Corrupt { path, detail }
        }),
        Box::new({
            let (path, detail) = at("read-only file system");
            Trouble::Unwritable { path, detail }
        }),
        Box::new({
            let (path, detail) = at("timed out");
            Trouble::Unlocked { path, detail }
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
