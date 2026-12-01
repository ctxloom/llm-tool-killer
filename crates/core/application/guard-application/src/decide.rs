//! How a command or a file edit reaches a decision.

use coded_diagnostic::Diagnostic;
use command_graph::Shell;
use command_rules::{Action, Config, Decision, Denial};
use guard_ports::config::Words;
use guard_ports::{Environment, Frontend, WrapperExpander};

use crate::{shell_from_path, InternalError, NoFrontend, UnknownHostShell};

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
    /// The analysis failed on a bug of ltk's (a panic, recovered): the
    /// verdict is the policy of `on_parse_error`, and `warnings` says so.
    pub panicked: bool,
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

/// Go's reason for a command it could not analyze, with `why` in it.
fn unanalyzable(why: &str) -> String {
    format!("could not analyze command ({why})")
}

/// The reason a truncated wrapper is denied with.
const TRUNCATED: &str = "nested command-wrapper depth exceeded (possible evasion)";

/// The account of a nested command that did not parse.
const NESTED_UNPARSED: &str = "a nested command (inside a wrapper such as bash -c/eval/cmd /c/pwsh -Command) could not be parsed";

impl Decider<'_> {
    /// The decision on `target`. This is the recover boundary of the whole
    /// analysis: a panic below is never the decision, it is the policy of
    /// `defaults.on_parse_error` (allow unless the config says deny), with
    /// a warning saying so. Every deny is a returned verdict, never a
    /// panic, so nothing here can swallow a legitimate one.
    pub fn decide(&self, target: Target<'_>) -> Verdict {
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.reach(target)));
        caught.unwrap_or_else(|panic| self.after_panic(target, panic.as_ref()))
    }

    fn denies_the_unanalyzable(&self) -> bool {
        self.config.defaults.on_parse_error == Action::Deny
    }

    fn after_panic(&self, target: Target<'_>, panic: &(dyn std::any::Any + Send)) -> Verdict {
        let detail = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".to_string());
        let deny = self.denies_the_unanalyzable();
        let subject = match target {
            Target::Command(command) => command.to_string(),
            Target::Path(path) => format!("file {path}"),
        };
        let parse_error = format!("internal error: {detail}");
        let warning = InternalError {
            subject,
            detail: detail.clone(),
            outcome: if deny { "DENIED" } else { "ALLOWED" }.to_string(),
        };
        let mut verdict = Verdict::unanalyzed(!deny, parse_error);
        if deny {
            verdict.reason = format!(
                "could not analyze command (internal error: {detail}); defaults.on_parse_error is deny"
            );
        }
        verdict.warnings.push(Box::new(warning));
        verdict.panicked = true;
        verdict
    }

    fn reach(&self, target: Target<'_>) -> Verdict {
        match target {
            Target::Path(path) => Verdict::of(self.config.evaluate_path(path)),
            Target::Command(command) => self.reach_command(command.trim()),
        }
    }

    /// The shell to parse with, and the warnings of how it was found:
    /// forced, else the config's, else `$SHELL`'s, else bash.
    fn resolve_shell(&self) -> (Shell, Vec<Box<dyn Diagnostic>>) {
        if let Some(shell) = self.force.0.or(self.config.defaults.shell) {
            return (shell, Vec::new());
        }
        let host = self
            .environment
            .var("SHELL")
            .filter(|s| !s.trim().is_empty());
        match host.as_deref().map(|text| (text, shell_from_path(text))) {
            Some((_, Some(shell))) => (shell, Vec::new()),
            Some((text, None)) => (
                Shell::Bash,
                vec![Box::new(UnknownHostShell {
                    value: text.to_string(),
                    parsed_as: Shell::Bash.name().to_string(),
                }) as Box<dyn Diagnostic>],
            ),
            None => (Shell::Bash, Vec::new()),
        }
    }

    fn reach_command(&self, command: &str) -> Verdict {
        let (shell, warnings) = self.resolve_shell();
        let mut verdict = self.reach_command_in(shell, command);
        verdict.shell = Some(shell);
        verdict.warnings.extend(warnings);
        verdict
    }

    fn reach_command_in(&self, shell: Shell, command: &str) -> Verdict {
        if command.is_empty() {
            return Verdict::allowed();
        }
        let parsed = match self.frontends.iter().find(|f| f.shells().contains(&shell)) {
            Some(frontend) => frontend
                .parse(shell, command)
                .map_err(|failure| self.words.message(&*failure.reason)),
            None => Err(self.words.message(&NoFrontend {
                shell: shell.name().to_string(),
            })),
        };
        let mut script = match parsed {
            Ok(script) => script,
            Err(why) => return self.unparsed(why),
        };
        let left = self.wrappers.expand(&mut script);
        if left.truncated {
            let mut verdict = Verdict::unanalyzed(false, String::new());
            verdict.reason = TRUNCATED.to_string();
            return verdict;
        }
        let decision = self.config.evaluate(&script);
        if left.unanalyzed {
            if self.denies_the_unanalyzable() {
                let mut verdict = Verdict::unanalyzed(false, NESTED_UNPARSED.to_string());
                verdict.reason = unanalyzable(NESTED_UNPARSED);
                return verdict;
            }
            // Whatever was salvaged is matched all the same, and a deny
            // there wins, as an analyzed deny.
            if matches!(decision, Decision::Deny(_)) {
                return Verdict::of(decision);
            }
            return Verdict::unanalyzed(true, NESTED_UNPARSED.to_string());
        }
        Verdict::of(decision)
    }

    /// A command that did not parse: the policy of `on_parse_error`.
    fn unparsed(&self, why: String) -> Verdict {
        let deny = self.denies_the_unanalyzable();
        let mut verdict = Verdict::unanalyzed(!deny, why.clone());
        if deny {
            verdict.reason = unanalyzable(&why);
        }
        verdict
    }
}

impl Verdict {
    fn allowed() -> Verdict {
        Verdict {
            allow: true,
            reason: String::new(),
            suggest: String::new(),
            unanalyzed: false,
            parse_error: String::new(),
            denial: None,
            shell: None,
            warnings: Vec::new(),
            panicked: false,
        }
    }

    /// A verdict reached without the command being analyzed.
    fn unanalyzed(allow: bool, parse_error: String) -> Verdict {
        Verdict {
            allow,
            unanalyzed: true,
            parse_error,
            ..Verdict::allowed()
        }
    }

    /// What the rules decided.
    fn of(decision: Decision) -> Verdict {
        match decision {
            Decision::Allow => Verdict::allowed(),
            Decision::Deny(denial) => Verdict {
                allow: false,
                reason: denial.reason.clone(),
                suggest: denial.suggest.clone(),
                denial: Some(denial),
                ..Verdict::allowed()
            },
        }
    }
}

#[cfg(test)]
#[path = "decide.test.rs"]
mod tests;
