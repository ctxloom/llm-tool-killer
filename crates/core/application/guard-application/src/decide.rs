//! How a command or a file edit reaches a decision.

use command_graph::Shell;
use command_rules::{Config, Denial};
use guard_ports::config::Words;
use guard_ports::{Environment, Frontend, WrapperExpander};

/// What the decision is of: a shell command, or the file an edit targets.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    Command(&'a str),
    Path(&'a str),
}

/// The operator's word on the dialect: `--shell`.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Force(pub Option<Shell>);

/// What a decision came to, and how.
#[derive(Debug)]
pub struct Verdict {
    pub allow: bool,
    pub reason: String,
    pub suggest: String,
    /// Reached without fully parsing the command.
    pub unanalyzed: bool,
    pub parse_error: String,
    /// The rule that denied, when one did.
    pub denial: Option<Denial>,
    /// The dialect a command was parsed as; none for a file edit.
    pub shell: Option<Shell>,
    pub warnings: Vec<Box<dyn coded_diagnostic::Diagnostic>>,
}

/// What a decision is made with.
pub struct Decider<'a> {
    pub config: &'a Config,
    pub force: Force,
    pub frontends: &'a [&'a dyn Frontend],
    pub wrappers: &'a dyn WrapperExpander,
    pub environment: &'a dyn Environment,
    pub words: &'a dyn Words,
}

impl Decider<'_> {
    pub fn decide(&self, _target: Target<'_>) -> Verdict {
        Verdict {
            allow: true,
            reason: String::new(),
            suggest: String::new(),
            unanalyzed: false,
            parse_error: String::new(),
            denial: None,
            shell: None,
            warnings: Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "decide.test.rs"]
mod tests;
