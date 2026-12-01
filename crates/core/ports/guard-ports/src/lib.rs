//! The guard's ports: frontends, the rules source, submodules, the confirm
//! store, the clock, the environment and the hook installer
//! (ltk-rs-port.plan.md §3.2). Each slice brings the ports it drives: S3
//! the [`Frontend`] and the [`Environment`] it expands words against.

pub mod config;

use coded_diagnostic::Diagnostic;
use command_graph::{Script, Shell};

/// Lowers a command line in one of its dialects to the command graph
/// (Go's `frontend.Frontend`).
pub trait Frontend {
    /// The dialects it parses.
    fn shells(&self) -> &[Shell];

    /// `source` lowered as `shell` (always one of [`Frontend::shells`]),
    /// or refused. A frontend never panics out of here: a fault of its
    /// own is a refusal, so the caller's `on_parse_error` decides, as it
    /// does for input that does not parse.
    fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure>;
}

/// A command line a frontend could not lower: what it salvaged (possibly
/// nothing, but always a script in the asked dialect) and why.
#[derive(Debug)]
pub struct ParseFailure {
    pub salvaged: Script,
    pub reason: Box<dyn Diagnostic + Send + Sync>,
}

/// The environment of the process whose command is guarded, which the
/// hook inherits: what a frontend resolves a variable or a `~user` to.
pub trait Environment: Sync {
    /// The variable `name`, when it is set.
    fn var(&self, name: &str) -> Option<String>;

    /// The home directory of the user `name`, when there is one.
    fn home_of(&self, user: &str) -> Option<String>;
}
