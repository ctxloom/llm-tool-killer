//! What the rules source reports: a config that cannot be read, and the
//! note that none was found.

use std::fmt;

use crate::load::LoadError;
use coded_diagnostic::{code, Arg, Diagnostic};

/// A config that could not be read or does not load.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReadError {
    /// The file could not be read: its path, and the system's account.
    Unreadable { path: String, detail: String },
    /// The file does not load: the loader's refusal (a version, YAML, the
    /// decode, or the rule language's own).
    Refused(LoadError),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for ReadError {
    fn code(&self) -> &str {
        match self {
            ReadError::Unreadable { .. } => code!("unreadable"),
            ReadError::Refused(_) => code!("refused"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            ReadError::Unreadable { path, detail } => vec![
                ("path", Arg::Str(path.clone())),
                ("ext_err_txt", Arg::Str(detail.clone())),
            ],
            ReadError::Refused(error) => vec![("error", Arg::nested(error))],
        }
    }
}

/// No config was found from the working directory up: nothing is gated.
/// The names searched are an arg, so the note names them as Go's does.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NoConfig;

impl fmt::Display for NoConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for NoConfig {
    fn code(&self) -> &str {
        code!("no-config")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("searched", Arg::Str(crate::SEARCHED.join(", ")))]
    }
}

/// A key the document does not have a place for: where it is, and the keys
/// that belong there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownKey {
    pub key: String,
    /// Its place in the document: `rules[0].colour`.
    pub at: String,
    pub expected: Vec<String>,
}

impl fmt::Display for UnknownKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnknownKey {
    fn code(&self) -> &str {
        code!("unknown-key")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("key", Arg::Str(self.key.clone())),
            ("at", Arg::Str(self.at.clone())),
            ("expected", Arg::Str(self.expected.join(", "))),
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
    use crate::load::LoadProblem;
    let refused = crate::parse(Some(".ltk/config.yaml"), "schema_version: 2\n")
        .expect_err("a stamp above the current one is refused");
    vec![
        Box::new(ReadError::Unreadable {
            path: ".ltk/config.yaml".to_string(),
            detail: "permission denied".to_string(),
        }),
        Box::new(ReadError::Refused(refused)),
        Box::new(LoadError {
            kind: crate::KIND.to_string(),
            source: None,
            problem: LoadProblem::Yaml {
                detail: "line 1: unterminated quote".to_string(),
            },
        }),
        Box::new(LoadProblem::Yaml {
            detail: "line 3: bad indentation".to_string(),
        }),
        Box::new(LoadProblem::NotAMapping),
        Box::new(LoadProblem::BadVersion {
            key: crate::STAMP.to_string(),
            text: "one".to_string(),
        }),
        Box::new(LoadProblem::TooNew {
            found: 2,
            current: crate::CURRENT,
        }),
        Box::new(LoadProblem::TooOld {
            found: 0,
            oldest: crate::CURRENT,
        }),
        Box::new(LoadProblem::Decode(
            coded_diagnostic::Report::new(coded_diagnostic::code!("decode"))
                .arg("ext_err_txt", "unknown field"),
        )),
        Box::new(NoConfig),
        Box::new(UnknownKey {
            key: "version".to_string(),
            at: "version".to_string(),
            expected: vec![crate::STAMP.to_string(), "rules".to_string()],
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
