//! Help as cobra lays it out (cobra 1.10.2's default help and usage
//! functions, pflag's flag usages), over a tree of [`Spec`]s: the help Go
//! ltk prints, for whatever commands and flags the tree holds.
//!
//! - **Help:** the command's long text (or its short line), right-trimmed,
//!   and a blank line; then its usage, when it runs or groups commands.
//! - **Usage:** the usage line (`<path> [flags]` when it takes flags) for a
//!   command that runs, `<path> [command]` for one that groups commands;
//!   its examples; the commands under it, sorted, each padded to the
//!   longest name among them (11 at least); its own flags and then the
//!   flags it inherits, each list sorted and aligned on its own; the
//!   closing `Use "<path> [command] --help"` line.
//! - **A flag's line:** `  -x, --name` or `      --name`, ` string` for a
//!   text flag, padded to the list's longest, then its usage and a
//!   non-empty text default as `(default "x")`.
//! - **The default flags:** a command's help lists `-h, --help` (`help
//!   for <name>`) and the root's `-v, --version` (`version for <name>`),
//!   which cobra adds as the command runs. The root's usage printed for an
//!   unknown help topic lists neither: the root never ran.

use crate::cobra::Spec;

/// The help of the command at the end of `path` (the root first).
pub(crate) fn help<A>(path: &[&Spec<A>]) -> String {
    let _ = path;
    todo!("guard-cli: cobra's help")
}

/// What the `help` command prints for `words` that name no command:
/// cobra's `Unknown help topic` line, then the root's usage.
pub(crate) fn unknown_topic<A>(root: &Spec<A>, words: &[String]) -> String {
    let _ = (root, words);
    todo!("guard-cli: cobra's unknown help topic")
}

#[cfg(test)]
#[path = "help.test.rs"]
mod tests;
