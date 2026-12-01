//! Why an engine cannot read or merge into its settings.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// Why an engine's settings cannot be read, merged into or found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum EngineError {
    /// The settings are not JSON the engine reads: its parser's account.
    Parse { ext_err_txt: String },
    /// The settings are JSON, but not an object.
    NotADocument,
    /// A settings field that must be an object is not one.
    NotAnObject { key: String },
    /// A settings field that must be an array is not one.
    NotAnArray { key: String },
    /// The user's settings were asked for and the home directory is not
    /// known: the host's account of it.
    NoHome { ext_err_txt: String },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for EngineError {}

impl Diagnostic for EngineError {
    fn code(&self) -> &str {
        match self {
            EngineError::Parse { .. } => code!("settings-parse"),
            EngineError::NotADocument => code!("settings-not-a-document"),
            EngineError::NotAnObject { .. } => code!("settings-not-an-object"),
            EngineError::NotAnArray { .. } => code!("settings-not-an-array"),
            EngineError::NoHome { .. } => code!("no-home"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            EngineError::Parse { ext_err_txt } | EngineError::NoHome { ext_err_txt } => {
                vec![("ext_err_txt", Arg::Str(ext_err_txt.clone()))]
            }
            EngineError::NotADocument => Vec::new(),
            EngineError::NotAnObject { key } | EngineError::NotAnArray { key } => {
                vec![("key", Arg::Str(key.clone()))]
            }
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
        Box::new(EngineError::Parse {
            ext_err_txt: s("unexpected EOF"),
        }),
        Box::new(EngineError::NotADocument),
        Box::new(EngineError::NotAnObject { key: s("hooks") }),
        Box::new(EngineError::NotAnArray {
            key: s("PreToolUse"),
        }),
        Box::new(EngineError::NoHome {
            ext_err_txt: s("$HOME is not defined"),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
