//! What can go wrong asking PowerShell to parse a command line.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// A command line PowerShell could not be got to parse, and why.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PwshError {
    /// No `pwsh` or `powershell` is on the PATH.
    Unavailable,
    /// The parse overran its deadline and its process tree was killed:
    /// told apart from any other kill, so an operator can tell "PowerShell
    /// is slow here, raise the limit" from "something is killing it".
    TimedOut { deadline: String },
    /// The interpreter could not be run, or ran and failed: the system's
    /// account (a signal, an exit status) and the interpreter's stderr.
    RunFailed { detail: String, stderr: String },
    /// The parser's answer is not the JSON this frontend reads.
    Undecodable { detail: String },
    /// PowerShell parsed it and reported errors: what was lowered anyway
    /// is salvaged, but the command line is not understood whole.
    ParseErrors { detail: String },
}

impl fmt::Display for PwshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for PwshError {
    fn code(&self) -> &str {
        match self {
            PwshError::Unavailable => code!("unavailable"),
            PwshError::TimedOut { .. } => code!("timed-out"),
            PwshError::RunFailed { .. } => code!("run-failed"),
            PwshError::Undecodable { .. } => code!("undecodable"),
            PwshError::ParseErrors { .. } => code!("parse-errors"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            PwshError::Unavailable => Vec::new(),
            PwshError::TimedOut { deadline } => vec![("deadline", Arg::Str(deadline.clone()))],
            PwshError::RunFailed { detail, stderr } => vec![
                ("ext_err_txt", Arg::Str(detail.clone())),
                ("stderr", Arg::Str(stderr.clone())),
            ],
            PwshError::Undecodable { detail } => vec![("ext_err_txt", Arg::Str(detail.clone()))],
            PwshError::ParseErrors { detail } => vec![("detail", Arg::Str(detail.clone()))],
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
        Box::new(PwshError::Unavailable),
        Box::new(PwshError::TimedOut {
            deadline: "5s".to_string(),
        }),
        Box::new(PwshError::RunFailed {
            detail: "exit status: 1".to_string(),
            stderr: "Parser.ParseInput blew up".to_string(),
        }),
        Box::new(PwshError::Undecodable {
            detail: "expected value at line 1 column 1".to_string(),
        }),
        Box::new(PwshError::ParseErrors {
            detail: "Missing closing '}'".to_string(),
        }),
    ]
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
