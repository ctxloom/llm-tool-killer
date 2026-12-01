//! The frontends' registry and the wrapper re-parse loop over it (Go's
//! `frontend.Registry` and `ExpandWrappers`).
//!
//! A command that runs another given inline (`bash -c "..."`, `eval`,
//! `cmd /c`, `pwsh -Command`, `env -S`, and the argv-prepending `env`,
//! `timeout`, ...) is a trivial way past a rule, so the inner command is
//! lowered too and appended to the wrapper command's nested scripts, where
//! the evaluator's walk finds it. The tables are command-graph's; what
//! lowers the inner string is whatever frontend the registry holds for the
//! inner dialect.

use command_graph::{prefix_wrapped, wrapped_command, Pipeline, Script, Shell, SimpleCommand};
use guard_ports::{Frontend, ParseFailure, WrapperExpander};

use crate::UnsupportedShell;

/// How deep wrappers are re-parsed (`bash -c "bash -c '...'"`). A wrapper
/// found at this nesting level or below is left unexpanded and reported
/// [`Expansion::truncated`], so the caller fails CLOSED. The cap gates
/// RE-PARSING only: nested scripts a frontend already lowered (command
/// substitutions) are walked past it and never truncate on their own.
pub const MAX_WRAP_DEPTH: usize = 8;

/// What expanding the wrappers of a script could not do. Either is a
/// reason for the caller to fail closed (or to apply `on_parse_error`):
/// rules judged against a graph that dropped part of the command are
/// judged blind.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub struct Expansion {
    /// A wrapper sat at [`MAX_WRAP_DEPTH`] or deeper and was not read: its
    /// inner command string was never parsed.
    pub truncated: bool,
    /// A wrapper's inner command string could not be parsed at all (a
    /// syntax error, or a dialect no registered frontend reads). What the
    /// frontend salvaged is still appended: dropping it would fail open.
    pub unanalyzed: bool,
}

/// The frontends, by the dialects they report.
#[derive(Default)]
pub struct Frontends<'a> {
    all: Vec<Box<dyn Frontend + Send + Sync + 'a>>,
    /// Each dialect and the frontend that reads it; the last entry for a
    /// dialect is the one that does.
    by_shell: Vec<(Shell, usize)>,
    /// Every dialect some frontend reads, each once.
    shells: Vec<Shell>,
}

impl<'a> Frontends<'a> {
    pub fn new() -> Frontends<'a> {
        Frontends::default()
    }

    /// Adds `frontend` for each dialect it reports; a later registration
    /// for the same dialect wins, which lets a caller override a default.
    pub fn register(&mut self, frontend: Box<dyn Frontend + Send + Sync + 'a>) {
        let index = self.all.len();
        for shell in frontend.shells() {
            self.by_shell.push((*shell, index));
            if !self.shells.contains(shell) {
                self.shells.push(*shell);
            }
        }
        self.all.push(frontend);
    }

    /// Whether some frontend reads `shell`.
    pub fn reads(&self, shell: Shell) -> bool {
        self.index_of(shell).is_some()
    }

    /// `source` lowered as `shell` by the frontend registered for it. A
    /// dialect with none is refused with an empty script of that dialect.
    pub fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure> {
        match self.index_of(shell) {
            Some(index) => self.all[index].parse(shell, source),
            None => Err(ParseFailure {
                salvaged: Script {
                    shell,
                    pipelines: Vec::new(),
                },
                reason: Box::new(UnsupportedShell { shell }),
            }),
        }
    }

    fn index_of(&self, shell: Shell) -> Option<usize> {
        self.by_shell
            .iter()
            .rev()
            .find_map(|(s, index)| (*s == shell).then_some(*index))
    }

    /// Lowers the inner command of every wrapper in `script`, however deep
    /// the substitutions it sits in, appending it to the wrapper command's
    /// nested scripts, and says what could not be read.
    ///
    /// The walk holds its own stack: no depth of nesting exhausts the
    /// thread's.
    pub fn expand_wrappers(&self, script: &mut Script) -> Expansion {
        let mut outcome = Expansion::default();
        // Each entry is the way down to a script: (pipeline, command,
        // nested index) at each level.
        let mut pending: Vec<Vec<(usize, usize, usize)>> = vec![Vec::new()];
        while let Some(path) = pending.pop() {
            let at_cap = path.len() >= MAX_WRAP_DEPTH;
            let owner = script_at(script, &path);
            let shell = owner.shell;
            for (pi, pipeline) in owner.pipelines.iter_mut().enumerate() {
                for (ci, command) in pipeline.commands.iter_mut().enumerate() {
                    self.expand_command(command, shell, at_cap, &mut outcome);
                    for ni in 0..command.nested.len() {
                        let mut below = path.clone();
                        below.push((pi, ci, ni));
                        pending.push(below);
                    }
                }
            }
        }
        outcome
    }

    fn expand_command(
        &self,
        command: &mut SimpleCommand,
        shell: Shell,
        at_cap: bool,
        outcome: &mut Expansion,
    ) {
        if let Some(wrapped) = wrapped_command(&command.argv, shell) {
            if !wrapped.inner.is_empty() {
                if at_cap {
                    outcome.truncated = true;
                } else if !self.reads(wrapped.shell) {
                    outcome.unanalyzed = true;
                } else {
                    // Append what the frontend salvaged even on a refusal:
                    // dropping it would fail open.
                    match self.parse(wrapped.shell, &wrapped.inner) {
                        Ok(nested) => command.nested.push(nested),
                        Err(failure) => {
                            outcome.unanalyzed = true;
                            command.nested.push(failure.salvaged);
                        }
                    }
                }
            }
        }
        // An argv-prepending wrapper's inner command is already argv: a
        // same-dialect nested command, for the walk (and further
        // expansion) to see.
        if let Some(inner) = prefix_wrapped(&command.argv) {
            if at_cap {
                outcome.truncated = true;
            } else {
                command.nested.push(Script {
                    shell,
                    pipelines: vec![Pipeline {
                        connector: Default::default(),
                        commands: vec![SimpleCommand {
                            argv: inner,
                            ..SimpleCommand::default()
                        }],
                    }],
                });
            }
        }
    }
}

/// The registry is itself the guard's frontend for every dialect any of its
/// frontends reads.
impl Frontend for Frontends<'_> {
    fn shells(&self) -> &[Shell] {
        &self.shells
    }

    fn parse(&self, shell: Shell, source: &str) -> Result<Script, ParseFailure> {
        Frontends::parse(self, shell, source)
    }
}

/// ... and the guard's wrapper expander.
impl WrapperExpander for Frontends<'_> {
    fn expand(&self, script: &mut Script) -> guard_ports::Expanded {
        let left = self.expand_wrappers(script);
        guard_ports::Expanded {
            truncated: left.truncated,
            unanalyzed: left.unanalyzed,
        }
    }
}

/// The script `path` leads to.
fn script_at<'a>(root: &'a mut Script, path: &[(usize, usize, usize)]) -> &'a mut Script {
    let mut script = root;
    for &(pi, ci, ni) in path {
        script = &mut script.pipelines[pi].commands[ci].nested[ni];
    }
    script
}

#[cfg(test)]
#[path = "frontends.test.rs"]
mod tests;
