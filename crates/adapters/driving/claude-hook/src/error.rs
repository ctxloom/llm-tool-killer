//! Why a hook payload cannot be read.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// A payload that is not JSON, or not the shape the hook wire has: the
/// decoder's own account of it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Undecodable {
    pub detail: String,
}

impl fmt::Display for Undecodable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for Undecodable {
    fn code(&self) -> &str {
        code!("undecodable")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("detail", Arg::Str(self.detail.clone()))]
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
    vec![Box::new(Undecodable {
        detail: "unexpected end of JSON input".to_string(),
    })]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
