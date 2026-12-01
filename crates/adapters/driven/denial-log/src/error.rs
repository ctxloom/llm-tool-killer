//! Why the denial log cannot be appended to or read.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// The denial log could not be used.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LogError {
    /// A line could not be appended: the log, and the system's account.
    AppendFailed { path: String, ext_err_txt: String },
    /// The log could not be read.
    ReadFailed { path: String, ext_err_txt: String },
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for LogError {
    fn code(&self) -> &str {
        match self {
            LogError::AppendFailed { .. } => code!("append-failed"),
            LogError::ReadFailed { .. } => code!("read-failed"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let (LogError::AppendFailed { path, ext_err_txt }
        | LogError::ReadFailed { path, ext_err_txt }) = self;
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
    let s = |v: &str| v.to_string();
    vec![
        Box::new(LogError::AppendFailed {
            path: s(".ltk/denials.jsonl"),
            ext_err_txt: s("permission denied"),
        }),
        Box::new(LogError::ReadFailed {
            path: s(".ltk/denials.jsonl"),
            ext_err_txt: s("permission denied"),
        }),
    ]
}
