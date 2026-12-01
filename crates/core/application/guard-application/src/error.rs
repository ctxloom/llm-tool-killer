//! What the config's use cases refuse with.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// The config has problems, so there are no effective rules to show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ConfigInvalid {
    pub path: String,
    pub count: usize,
}

impl fmt::Display for ConfigInvalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for ConfigInvalid {
    fn code(&self) -> &str {
        code!("config-invalid")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("path", Arg::Str(self.path.clone())),
            ("count", Arg::Uint(self.count as u64)),
        ]
    }
}

/// Why a use case gave no answer: it failed (something broke), or it
/// declined (the state forbids it).
#[derive(Debug)]
pub enum Refused {
    Failed(Box<dyn Diagnostic>),
    Declined(Box<dyn Diagnostic>),
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    vec![Box::new(ConfigInvalid {
        path: "/w/.ltk.yaml".to_string(),
        count: 2,
    })]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
