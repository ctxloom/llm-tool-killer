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
        self.argv.first().map_or("", String::as_str)
    }

    /// `argv[1..]`, empty when there are none.
    pub fn args(&self) -> &[String] {
        self.argv.get(1..).unwrap_or_default()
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
    pub fn walk<'a, B>(
        &'a self,
        mut visit: impl FnMut(&'a Script, &'a SimpleCommand) -> ControlFlow<B>,
    ) -> ControlFlow<B> {
        // Each frame is a script and the commands of it still to visit;
        // a command's nested scripts are pushed above its own script's
        // frame, the first on top, so each is walked whole where the
        // command stands.
        let mut stack = vec![(self, commands_of(self))];
        while let Some((owner, commands)) = stack.last_mut() {
            let owner: &'a Script = owner;
            let Some(command) = commands.next() else {
                stack.pop();
                continue;
            };
            visit(owner, command)?;
            stack.extend(
                command
                    .nested
                    .iter()
                    .rev()
                    .map(|nested| (nested, commands_of(nested))),
            );
        }
        ControlFlow::Continue(())
    }

    /// Every simple command reachable from the script, nested ones
    /// included, in walk order.
    pub fn commands(&self) -> Vec<&SimpleCommand> {
        let mut commands = Vec::new();
        let _: ControlFlow<()> = self.walk(|_, command| {
            commands.push(command);
            ControlFlow::Continue(())
        });
        commands
    }
}

/// A script's commands, pipeline by pipeline.
fn commands_of(script: &Script) -> impl Iterator<Item = &SimpleCommand> {
    script.pipelines.iter().flat_map(|p| p.commands.iter())
}

/// A script is dropped with a stack of its own, as it is walked: the
/// nested scripts of every command are taken out and dropped one level at
/// a time, so no depth of nesting recurses.
impl Drop for Script {
    fn drop(&mut self) {
        let mut nested: Vec<Script> = Vec::new();
        take_nested(self, &mut nested);
        while let Some(mut script) = nested.pop() {
            take_nested(&mut script, &mut nested);
        }
    }
}

/// Every nested script of `script`'s commands, moved onto `into`.
fn take_nested(script: &mut Script, into: &mut Vec<Script>) {
    for pipeline in &mut script.pipelines {
        for command in &mut pipeline.commands {
            into.append(&mut command.nested);
        }
    }
}

#[cfg(test)]
#[path = "ir.test.rs"]
mod tests;
