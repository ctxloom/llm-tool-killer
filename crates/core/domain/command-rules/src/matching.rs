//! Whether one command meets a command rule's match ([`CommandMatch`]),
//! and whether one path meets a path rule's ([`PathRule`]), as Go's
//! `CommandMatch.matches` and `PathMatch.matchesPath` judge them.
//!
//! A command is judged as the firewall-rule model has it: each pattern
//! against ONE whole argv element, classified first (program, operand or
//! option, by the dialect's conventions), never "does this text appear
//! anywhere". Which operand a pattern meets is the action's: a deny's
//! patterns are an ordered subsequence of the operands (a value-taking
//! option's value among them cannot push the subcommand out of reach,
//! which only widens a deny), an allow's a prefix from the first operand
//! (or the exact operands), since a subsequence allow would clear
//! `git commit -m status --no-verify` as `git status`.

use std::borrow::Cow;
use std::sync::LazyLock;

use command_graph::{base_name, Job, Shell, SimpleCommand};
use regex::Regex;

use crate::glob::glob_match;
use crate::{Alignment, Background, CommandMatch, PathRule, Pattern};

/// The programs whose own effect is to detach a job, as a trailing `&`
/// does: kept here, not read from the wrapper tables, which answer
/// another question (what to strip to see the command wrapped). disown
/// wraps nothing, but running it is itself the detaching.
const DETACHING: [&str; 3] = ["nohup", "setsid", "disown"];

/// Letters, as Go's unicode.IsLetter has them: the general category L
/// (regex's Unicode tables, which may be a version ahead of Go's).
static LETTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\p{L}+$").expect("a fixed expression compiles"));

impl CommandMatch {
    /// Whether `command`, owned by a script in `shell`, meets every
    /// condition of the match. A match with no condition meets nothing.
    ///
    /// `shells:` is judged against the owning script's dialect; the
    /// command's own arguments are classified by the dialect its program
    /// is when that is a shell (`pwsh -Recurse` run from bash is pwsh's
    /// `-Recurse`, no cluster of POSIX letters), else by the owner's.
    pub(crate) fn matches(&self, shell: Shell, command: &SimpleCommand) -> bool {
        if !self.has_condition() {
            return false;
        }
        if !self.shells.is_empty() && !self.shells.contains(&shell) {
            return false;
        }
        let own = Shell::of_program(command.program()).unwrap_or(shell);
        if self.backgrounded == Background::Required && !detached(command, own) {
            return false;
        }
        if !self.command.is_empty() && !self.matches_command(&command.argv, own) {
            return false;
        }
        self.matches_args(&with_clusters(command.args(), own))
    }

    fn has_condition(&self) -> bool {
        !self.command.is_empty()
            || !self.args_any.is_empty()
            || !self.args_all.is_empty()
            || !self.unless.is_empty()
            || !self.shells.is_empty()
            || self.backgrounded == Background::Required
    }

    /// The program pattern against the program's names; the operand
    /// patterns against the operands, aligned as the match aligns them.
    fn matches_command(&self, argv: &[String], shell: Shell) -> bool {
        let (Some((program, patterns)), Some((argv0, args))) =
            (self.command.split_first(), argv.split_first())
        else {
            return false;
        };
        let [written, base] = program_names(argv0, shell);
        if !program.is_match(&written) && !program.is_match(&base) {
            return false;
        }
        let operands: Vec<&str> = args
            .iter()
            .map(String::as_str)
            .filter(|arg| !is_option(arg, shell))
            .collect();
        match self.align {
            Alignment::Exact => {
                operands.len() == args.len()
                    && operands.len() == patterns.len()
                    && prefix(patterns, &operands)
            }
            Alignment::Prefix => prefix(patterns, &operands),
            Alignment::Subsequence => subsequence(patterns, &operands),
        }
    }

    /// The position-blind conditions over the (cluster-expanded)
    /// arguments: every `args_all` pattern meets one, some `args_any`
    /// pattern meets one, and no `unless` pattern meets any.
    fn matches_args(&self, args: &[Cow<'_, str>]) -> bool {
        let meets = |pattern: &Pattern| args.iter().any(|arg| pattern.is_match(arg));
        self.args_all.iter().all(meets)
            && (self.args_any.is_empty() || self.args_any.iter().any(meets))
            && !self.unless.iter().any(meets)
    }
}

/// Whether the command runs detached: its statement ended in `&`, or its
/// program is one that detaches.
fn detached(command: &SimpleCommand, shell: Shell) -> bool {
    command.job == Job::Background
        || DETACHING.contains(&&*program_names(command.program(), shell)[1])
}

/// The spellings of `argv0` a program pattern is tried against: as
/// written, and its last path element. Under cmd and pwsh both are lowered
/// and lose a trailing `.exe`, and a backslash separates too, as Windows
/// resolves a program; POSIX names are as written, a backslash in them a
/// character.
fn program_names(argv0: &str, shell: Shell) -> [Cow<'_, str>; 2] {
    match shell {
        Shell::Cmd | Shell::Pwsh => {
            let windows = |name: &str| {
                let lowered = go_text::to_lower(name);
                match lowered.strip_suffix(".exe") {
                    Some(stem) => stem.to_string(),
                    None => lowered,
                }
            };
            let slashed = argv0.replace('\\', "/");
            [
                Cow::Owned(windows(argv0)),
                Cow::Owned(windows(base_name(&slashed))),
            ]
        }
        Shell::Sh | Shell::Bash | Shell::Zsh | Shell::Mksh => {
            [Cow::Borrowed(argv0), Cow::Borrowed(base_name(argv0))]
        }
    }
}

/// Whether `arg` is an option in `shell`, not an operand: it starts with
/// `-` (POSIX and pwsh), or under cmd also `/`. A lone `-` (stdin) and the
/// empty word are operands.
fn is_option(arg: &str, shell: Shell) -> bool {
    if arg.is_empty() || arg == "-" {
        return false;
    }
    (shell == Shell::Cmd && arg.starts_with('/')) || arg.starts_with('-')
}

/// Pattern i against operand i from the first: a prefix, not "somewhere";
/// no patterns is a prefix of anything. An allow's alignment.
fn prefix(patterns: &[Pattern], operands: &[&str]) -> bool {
    patterns.len() <= operands.len()
        && patterns
            .iter()
            .zip(operands)
            .all(|(pattern, operand)| pattern.is_match(operand))
}

/// The patterns against operands in order, others between them. Taking
/// the earliest operand a pattern meets never keeps a later pattern from
/// meeting one, so greedy is complete. A deny's alignment.
fn subsequence(patterns: &[Pattern], operands: &[&str]) -> bool {
    let mut remaining = patterns;
    for operand in operands {
        match remaining.split_first() {
            None => break,
            Some((pattern, rest)) if pattern.is_match(operand) => remaining = rest,
            Some(_) => {}
        }
    }
    remaining.is_empty()
}

/// The arguments, then each letter of every POSIX short-option cluster as
/// a flag of its own (`-rf` also offers `-r` and `-f`), so a rule written
/// with separate flags meets a bundled invocation. A matcher's heuristic,
/// not a rewrite: getopt tools bundle, Go's flag package and `find` do
/// not, and cmd and pwsh never do.
fn with_clusters(args: &[String], shell: Shell) -> Vec<Cow<'_, str>> {
    let mut out: Vec<Cow<'_, str>> = args.iter().map(|a| Cow::Borrowed(a.as_str())).collect();
    for arg in args.iter().filter(|arg| is_cluster(arg, shell)) {
        out.extend(arg[1..].chars().map(|c| Cow::Owned(format!("-{c}"))));
    }
    out
}

/// A single dash and letters only, outside cmd and pwsh. (Go also asks
/// for more than two bytes, which only spares `-x` offering itself again.)
fn is_cluster(arg: &str, shell: Shell) -> bool {
    !matches!(shell, Shell::Cmd | Shell::Pwsh)
        && arg.starts_with('-')
        && !arg[1..].starts_with('-')
        && LETTERS.is_match(&arg[1..])
}

impl PathRule {
    /// Whether a file edit of `file` is caught by one of the rule's
    /// patterns. The path is trimmed and its backslashes made slashes;
    /// each glob is tried against the path's last element, against the
    /// whole path, and as `**/` and the glob against the whole path, so a
    /// repository-relative glob catches the absolute paths editing tools
    /// pass. A trailing `/` is the whole subtree (`vendor/` is
    /// `vendor/**`). An unexpanded [`crate::SUBMODULES`] matches nothing.
    pub(crate) fn matches_path(&self, file: &str) -> bool {
        let file = file.trim().replace('\\', "/");
        if file.is_empty() {
            return false;
        }
        let base = base_name(&file);
        let glob = |pattern: &str, name: &str| glob_match(pattern, name) == Ok(true);
        self.path
            .iter()
            .filter(|pattern| *pattern != crate::SUBMODULES)
            .any(|pattern| {
                let pattern = match pattern.strip_suffix('/') {
                    Some(_) => Cow::Owned(format!("{}/**", pattern.trim_end_matches('/'))),
                    None => Cow::Borrowed(pattern.as_str()),
                };
                glob(&pattern, base)
                    || glob(&pattern, &file)
                    || glob(&format!("**/{pattern}"), &file)
            })
    }
}

#[cfg(test)]
#[path = "matching.test.rs"]
mod tests;
