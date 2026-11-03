//! The IR (Go's `ir.Script` and its parts): what every frontend lowers a
//! command line to, and what the rules are matched against.

use std::ops::ControlFlow;

use crate::Shell;

/// A whole command line, lowered: its pipelines in order, in the dialect
/// that owns them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub shell: Shell,
    pub pipelines: Vec<Pipeline>,
}

/// One or more simple commands joined by `|`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pipeline {
    /// How it joins the pipeline before it.
    pub connector: Connector,
    pub commands: Vec<SimpleCommand>,
}

/// The operator joining a pipeline to the one before it.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Connector {
    /// The script's first pipeline.
    #[default]
    First,
    /// `;` or a newline.
    Sequence,
    /// `&&`.
    And,
    /// `||`.
    Or,
}

/// One program invocation.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SimpleCommand {
    /// `NAME=value` prefixes.
    pub assignments: Vec<Assignment>,
    /// The program and its arguments, each resolved to its literal text as
    /// far as the frontend can.
    pub argv: Vec<String>,
    pub redirects: Vec<Redirect>,
    /// The scripts it embeds: `$(...)`, backquotes, `<(...)`, `( ... )`,
    /// a wrapper's body. Each owns its own dialect.
    pub nested: Vec<Script>,
    /// Whether the command runs detached from the session that started it.
    pub job: Job,
}

/// Whether a command runs in the foreground or detached.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Job {
    #[default]
    Foreground,
    /// Its statement ended in `&`: the frontend marks every command of a
    /// backgrounded statement (both sides of a pipe, every command of a
    /// backgrounded `&&` chain or subshell), as the job is detached whole.
    Background,
}

/// An environment prefix on a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub name: String,
    pub value: String,
}

/// One redirection; its target may be empty where it is not literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redirect {
    pub op: String,
    pub target: String,
}

impl SimpleCommand {
    /// `argv[0]`, or `""` when the command has no words (a bare redirect).
    pub fn program(&self) -> &str {
        unimplemented!("S2 red")
    }

    /// `argv[1..]`, empty when there are none.
    pub fn args(&self) -> &[String] {
        unimplemented!("S2 red")
    }
}

impl Script {
    /// Every simple command in source pre-order, nested scripts included
    /// where their command stands, each handed to `visit` with the script
    /// that directly OWNS it: a nested script (a wrapper's body, a
    /// substitution) may be in another dialect than the one the walk
    /// started from, and a rule scoped by `shells:` is judged against the
    /// owner's. `visit` breaks to stop the walk, which then breaks with
    /// its value.
    ///
    /// The walk holds its own stack, so no depth of nesting exhausts the
    /// thread's.
    pub fn walk<B>(
        &self,
        visit: impl FnMut(&Script, &SimpleCommand) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        let _ = visit;
        unimplemented!("S2 red")
    }

    /// Every simple command reachable from the script, nested ones
    /// included, in walk order.
    pub fn commands(&self) -> Vec<&SimpleCommand> {
        unimplemented!("S2 red")
    }
}

#[cfg(test)]
#[path = "ir.test.rs"]
mod tests;
