//! What the use cases report of their own.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};
use command_graph::Shell;

/// No frontend is registered for a dialect (Go's `ErrUnsupportedShell`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnsupportedShell {
    pub shell: Shell,
}

impl fmt::Display for UnsupportedShell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnsupportedShell {
    fn code(&self) -> &str {
        code!("unsupported-shell")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("shell", Arg::Str(self.shell.name().to_string()))]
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
    vec![Box::new(UnsupportedShell { shell: Shell::Cmd })]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
