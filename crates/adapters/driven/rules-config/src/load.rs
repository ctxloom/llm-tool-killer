//! The load refusals: a document that is not YAML this reader takes, is no
//! mapping, carries a stamp that is no integer or one this build does not
//! read, or does not decode.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic, Report};

/// A document that does not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    /// The document kind.
    pub kind: String,
    /// Where the document came from, if the caller said.
    pub source: Option<String>,
    pub problem: LoadProblem,
}

/// Why a document does not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadProblem {
    /// Not YAML the reader takes: the reader's account.
    Yaml { detail: String },
    /// The root is not a mapping.
    NotAMapping,
    /// The stamp under `key` is not a non-negative integer that fits.
    BadVersion { key: String, text: String },
    /// Written by a newer build than this one.
    TooNew { found: u32, current: u32 },
    /// Older than the oldest generation this build reads.
    TooOld { found: u32, oldest: u32 },
    /// The document does not decode into the rules document, or the rule
    /// language refuses it.
    Decode(Report),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl fmt::Display for LoadProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for LoadError {
    fn code(&self) -> &str {
        match self.source {
            Some(_) => code!("load-failed-at"),
            None => code!("load-failed"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let mut args = vec![
            ("kind", Arg::Str(self.kind.clone())),
            ("problem", Arg::nested(&self.problem)),
        ];
        if let Some(source) = &self.source {
            args.push(("source", Arg::Str(source.clone())));
        }
        args
    }
}

impl Diagnostic for LoadProblem {
    fn code(&self) -> &str {
        match self {
            LoadProblem::Yaml { .. } => code!("yaml"),
            LoadProblem::NotAMapping => code!("root-not-a-mapping"),
            LoadProblem::BadVersion { .. } => code!("version-not-an-integer"),
            LoadProblem::TooNew { .. } => code!("too-new"),
            LoadProblem::TooOld { .. } => code!("too-old"),
            LoadProblem::Decode(report) => report.code(),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            LoadProblem::Yaml { detail } => vec![("ext_err_txt", Arg::Str(detail.clone()))],
            LoadProblem::NotAMapping => Vec::new(),
            LoadProblem::BadVersion { key, text } => vec![
                ("key", Arg::Str(key.clone())),
                ("text", Arg::Str(text.clone())),
            ],
            LoadProblem::TooNew { found, current } => vec![
                ("found", Arg::from(*found)),
                ("current", Arg::from(*current)),
            ],
            LoadProblem::TooOld { found, oldest } => {
                vec![("found", Arg::from(*found)), ("oldest", Arg::from(*oldest))]
            }
            LoadProblem::Decode(report) => report.args(),
        }
    }
}
