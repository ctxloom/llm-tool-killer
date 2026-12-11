//! Why the lock record cannot be used.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// The lock record could not be used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StoreError {
    /// The record could not be read: the file, and the system's account.
    ReadFailed { path: String, ext_err_txt: String },
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for StoreError {
    fn code(&self) -> &str {
        match self {
            StoreError::ReadFailed { .. } => code!("read-failed"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let StoreError::ReadFailed { path, ext_err_txt } = self;
        vec![
            ("path", Arg::Str(path.clone())),
            ("ext_err_txt", Arg::Str(ext_err_txt.clone())),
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
    vec![Box::new(StoreError::ReadFailed {
        path: ".ltk/locks.yaml".to_string(),
        ext_err_txt: "permission denied".to_string(),
    })]
}
