//! The command graph: the IR every frontend lowers to ([`Script`]), its
//! walk ([`Script::walk`]), the dialects ([`Shell`]) and the dialect a
//! program itself is ([`Shell::of_program`]). The wrapper recognition
//! tables come with S4.
//!
//! The IR models the command graph, not a whole shell language: a script
//! is a sequence of pipelines, a pipeline one or more simple commands
//! joined by `|`, and a simple command a program with its argv, its
//! assignment prefixes, its redirects and the scripts it embeds
//! (substitutions, subshells, wrapper bodies), each of which owns its own
//! dialect. That is enough to answer what programs a command line would
//! run, and with what arguments.

use std::fmt;
use std::str::FromStr;

mod ir;
mod program;
mod wrap;

pub use ir::{Assignment, Connector, Job, Pipeline, Redirect, Script, SimpleCommand};
pub use program::base_name;
pub use wrap::{
    argv_base, join_words, prefix_wrapped, wrapped_command, InterpreterRule, Wrapped,
    INTERPRETER_RULES, PREFIX_PROGRAMS,
};

/// A shell dialect a command can be written in (Go's `ir.Shell`), named
/// as a config writes it.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Shell {
    Sh,
    Bash,
    Zsh,
    Mksh,
    Pwsh,
    Cmd,
}

impl Shell {
    /// Every dialect, in Go's order (`ir.KnownShells`).
    pub const ALL: [Shell; 6] = [
        Shell::Sh,
        Shell::Bash,
        Shell::Zsh,
        Shell::Mksh,
        Shell::Pwsh,
        Shell::Cmd,
    ];

    /// The dialect's name, as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Shell::Sh => "sh",
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Mksh => "mksh",
            Shell::Pwsh => "pwsh",
            Shell::Cmd => "cmd",
        }
    }
}

impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A name that is no dialect's: Go's `Valid` takes only the exact names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownShell(pub String);

impl FromStr for Shell {
    type Err = UnknownShell;

    fn from_str(name: &str) -> Result<Shell, UnknownShell> {
        Shell::ALL
            .into_iter()
            .find(|shell| shell.name() == name)
            .ok_or_else(|| UnknownShell(name.to_string()))
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
