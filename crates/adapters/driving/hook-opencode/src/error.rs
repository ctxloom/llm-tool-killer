//! Why a payload is not one the plugin sends.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// A payload that cannot be read as a call to check.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unreadable {
    /// Not JSON: the parser's account.
    NotJson { ext_err_txt: String },
    /// JSON, but no object.
    NotAnObject,
    /// An object that names no tool.
    NoTool,
    /// A payload of another trigger than the one before a tool: `event`.
    NotBeforeATool { event: String },
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Unreadable {
    fn code(&self) -> &str {
        match self {
            Unreadable::NotJson { .. } => code!("not-json"),
            Unreadable::NotAnObject => code!("not-an-object"),
            Unreadable::NoTool => code!("no-tool"),
            Unreadable::NotBeforeATool { .. } => code!("not-before-a-tool"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Unreadable::NotJson { ext_err_txt } => {
                vec![("ext_err_txt", Arg::Str(ext_err_txt.clone()))]
            }
            Unreadable::NotAnObject | Unreadable::NoTool => Vec::new(),
            Unreadable::NotBeforeATool { event } => vec![("event", Arg::Str(event.clone()))],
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
    vec![
        Box::new(Unreadable::NotJson {
            ext_err_txt: "unexpected EOF".to_string(),
        }),
        Box::new(Unreadable::NotAnObject),
        Box::new(Unreadable::NoTool),
        Box::new(Unreadable::NotBeforeATool {
            event: "tool.after".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
