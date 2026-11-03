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

use command_graph::{Shell, SimpleCommand};

use crate::{CommandMatch, PathRule};

impl CommandMatch {
    /// Whether `command`, owned by a script in `shell`, meets every
    /// condition of the match. A match with no condition meets nothing.
    ///
    /// `shells:` is judged against the owning script's dialect; the
    /// command's own arguments are classified by the dialect its program
    /// is when that is a shell (`pwsh -Recurse` run from bash is pwsh's
    /// `-Recurse`, no cluster of POSIX letters), else by the owner's.
    #[allow(dead_code, reason = "S2 red: the matcher calls it once implemented")]
    pub(crate) fn matches(&self, shell: Shell, command: &SimpleCommand) -> bool {
        let _ = (shell, command);
        unimplemented!("S2 red")
    }
}

impl PathRule {
    /// Whether a file edit of `file` is caught by one of the rule's
    /// patterns. The path is trimmed and its backslashes made slashes;
    /// each glob is tried against the path's last element, against the
    /// whole path, and as `**/` and the glob against the whole path, so a
    /// repository-relative glob catches the absolute paths editing tools
    /// pass. A trailing `/` is the whole subtree (`vendor/` is
    /// `vendor/**`). An unexpanded [`crate::SUBMODULES`] matches nothing.
    #[allow(dead_code, reason = "S2 red: the matcher calls it once implemented")]
    pub(crate) fn matches_path(&self, file: &str) -> bool {
        let _ = file;
        unimplemented!("S2 red")
    }
}

#[cfg(test)]
#[path = "matching.test.rs"]
mod tests;
