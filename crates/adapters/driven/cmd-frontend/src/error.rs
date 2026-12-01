//! Why a cmd command line could not be lowered whole.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// Tokens left over after a whole parse: the only way that happens is an
/// unmatched `)` at the top, where the parse stops so a group's caller can
/// consume it and no such caller exists. Real cmd.exe runs everything after
/// it verbatim, so what follows must not silently vanish from the graph.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnexpectedToken {
    pub token: String,
}

impl fmt::Display for UnexpectedToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnexpectedToken {
    fn code(&self) -> &str {
        code!("unexpected-token")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("token", Arg::Str(self.token.clone()))]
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
    vec![Box::new(UnexpectedToken {
        token: ")".to_string(),
    })]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
