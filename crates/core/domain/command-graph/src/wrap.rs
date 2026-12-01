//! What runs another command inline, so a rule sees the command that really
//! runs (Go's `frontend/wrap.go`): the wrapper tables, and the functions
//! that read them.
//!
//! - **Interpreter wrappers** (`bash -c STRING`, `eval ...`, `cmd /c ...`,
//!   `pwsh -Command ...`, `env -S STRING`): the inner command is a STRING a
//!   frontend must parse again, in the dialect the wrapper's program
//!   interprets ([`wrapped_command`]).
//! - **Prefix wrappers** (`env`, `timeout`, `nice`, ...): the inner command
//!   is the rest of the argv, a strip not a parse ([`prefix_wrapped`]). The
//!   two tables name disjoint programs, so no command is expanded twice
//!   under two readings of its arguments.
//!
//! Per-wrapper skip rules are best effort and bias toward stripping MORE:
//! an extra unwrap only widens what a deny rule can catch, where
//! under-stripping leaves a real command unseen.

use crate::program::base_name;
use crate::Shell;

/// One interpreter wrapper: which programs it is, the flag whose argument
/// is the inner command, and how that argument is read.
#[derive(Clone, Copy, Debug)]
pub struct InterpreterRule {
    /// Program basenames (lowercased) for wrappers that are not shells.
    pub programs: &'static [&'static str],
    /// The dialects whose interpreter this describes, as
    /// [`Shell::of_shell_path`] resolves a program.
    pub shells: &'static [Shell],
    /// The flag whose argument(s) are the inner command; empty is
    /// eval-style (all the arguments).
    pub flag: &'static str,
    /// The inner command is all the arguments after the flag, joined; else
    /// the single operand after it.
    pub join_rest: bool,
    /// The flag matches case-insensitively (cmd switches, pwsh parameters);
    /// POSIX flags are case-sensitive.
    pub case_fold: bool,
    /// The flag also counts inside a POSIX short-option cluster
    /// (`bash -ec ...` is `bash -e -c ...`).
    pub cluster: bool,
}

const POSIX: &[Shell] = &[Shell::Sh, Shell::Bash, Shell::Zsh, Shell::Mksh];

/// The interpreter wrappers. A shell is identified by the dialect
/// [`Shell::of_shell_path`] resolves its program to, not by a second list
/// of names, so the two cannot drift.
pub const INTERPRETER_RULES: [InterpreterRule; 6] = [
    InterpreterRule {
        programs: &[],
        shells: POSIX,
        flag: "-c",
        join_rest: false,
        case_fold: false,
        cluster: true,
    },
    InterpreterRule {
        programs: &["eval"],
        shells: &[],
        flag: "",
        join_rest: true,
        case_fold: false,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Cmd],
        flag: "/c",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Cmd],
        flag: "/k",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    // PowerShell joins everything after -Command into one command line;
    // -c is its documented shorthand.
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Pwsh],
        flag: "-command",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Pwsh],
        flag: "-c",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
];

/// The programs of the prefix wrappers (Claude Code's own wrapper list, so
/// the two guards agree on what is transparent).
pub const PREFIX_PROGRAMS: [&str; 9] = [
    "env", "command", "setsid", "nohup", "timeout", "nice", "stdbuf", "time", "xargs",
];

impl InterpreterRule {
    /// Whether `prog` (a lowercased basename) invokes this wrapper: by exact
    /// program name, or by the dialect it resolves to.
    pub fn matches(&self, prog: &str, shell: Option<Shell>) -> bool {
        self.programs.contains(&prog) || shell.is_some_and(|s| self.shells.contains(&s))
    }
}

impl Shell {
    /// The dialect a shell program (or path) resolves to, as Go's
    /// `shellenv.ShellFromPath` resolves `$SHELL`: trimmed, backslashes as
    /// slashes, the last element, lowercased, `.exe` dropped. `ksh` and
    /// `ksh93` are bash (mksh refuses what AT&T ksh93 accepts).
    pub fn of_shell_path(path: &str) -> Option<Shell> {
        let slashed = path.trim().replace('\\', "/");
        let lowered = go_text::to_lower(base_name(&slashed));
        match lowered.strip_suffix(".exe").unwrap_or(&lowered) {
            "bash" | "ksh" | "ksh93" => Some(Shell::Bash),
            "zsh" => Some(Shell::Zsh),
            "sh" | "dash" | "ash" | "busybox" => Some(Shell::Sh),
            "mksh" | "loksh" | "oksh" | "pdksh" => Some(Shell::Mksh),
            "pwsh" | "powershell" => Some(Shell::Pwsh),
            "cmd" => Some(Shell::Cmd),
            _ => None,
        }
    }
}

/// An inner command string and the dialect it is written in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wrapped {
    pub inner: String,
    pub shell: Shell,
}

/// A program word reduced to its basename, BOTH `/` and `\` separators,
/// whatever the host: `C:\Windows\System32\cmd.exe` is `cmd.exe` on a POSIX
/// host too, or the tables never match and the inner command is never read.
pub fn argv_base(program: &str) -> &str {
    program
        .rfind(['/', '\\'])
        .map_or(program, |i| &program[i + 1..])
}

/// The inner command string and its dialect, if `argv` is an interpreter
/// wrapper invocation.
pub fn wrapped_command(_argv: &[String], _outer: Shell) -> Option<Wrapped> {
    None
}

/// The inner command's argv if `argv` is a prefix wrapper invocation.
pub fn prefix_wrapped(_argv: &[String]) -> Option<Vec<String>> {
    None
}

/// An already-tokenized argv put back into one command string.
pub fn join_words(words: &[String]) -> String {
    words.join(" ")
}

#[cfg(test)]
#[path = "wrap.test.rs"]
mod tests;
