//! The command line as Go ltk reads it: cobra finding the command, pflag
//! parsing its flags (cobra 1.10.2, pflag 1.0.10, the versions Go ltk 0.7
//! links). Parity with Go is the owner's ruling (2026-11-02, "parity with
//! golang version"), and every answer ltk gives a malformed command line
//! (which word is a command, which a flag's value, what an error names,
//! when help wins and which `--format` an error is reported in) follows
//! from how these two read the words, so they are read here the same way,
//! over a tree of [`Spec`]s.
//!
//! - **Finding** ([`read`]): from the root, the first word that is no flag
//!   and no flag's value names the next command (cobra's `stripFlags`: a
//!   `--name` or a two-character `-x` with no `=` takes the next word as
//!   its value unless it is a switch the command already knows, and `--`
//!   ends the search). The default help and version flags are not known
//!   yet while finding, so `-h version` reads `version` as `-h`'s value.
//!   Words left at the root that name no command are an unknown command,
//!   with cobra's suggestions.
//! - **Parsing**: the found command's flags are its own, then its parents'
//!   persistent ones it does not shadow, then `-h`/`--help` and, on the
//!   root, `-v`/`--version`. Each word is read as pflag reads it, left to
//!   right, flags and positional words interspersed, `--` ending the flags;
//!   the first malformed word ends the parse, with whatever flags were set
//!   before it kept ([`Reading::Failed`]), which is what decides whether
//!   the error is reported in a structured `--format`.
//! - **Answering**: help when asked for (or the command only groups
//!   others), the version line when asked for on the root, the `help`
//!   command's topic, else the command's action.

/// One command: what cobra's `Command` declares that ltk uses.
#[derive(Clone, Debug)]
pub(crate) struct Spec<A> {
    /// The command's `Use`: its name, then whatever the usage line shows
    /// after it (`help [command]`).
    pub(crate) usage: String,
    /// One line, in its parent's command list.
    pub(crate) short: String,
    /// The help's text; the short line when empty.
    pub(crate) long: String,
    /// The help's examples, as written.
    pub(crate) example: String,
    pub(crate) kind: Kind<A>,
    /// The flags only this command takes.
    pub(crate) local: Vec<Flag>,
    /// The flags this command and every command under it take.
    pub(crate) persistent: Vec<Flag>,
    /// The commands under it, in the order added.
    pub(crate) commands: Vec<Spec<A>>,
}

/// What a command does when it is the one found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind<A> {
    /// Groups the commands under it: found alone, it answers its help.
    Group,
    /// Cobra's `help` command: answers the help of the command its words
    /// name.
    Help,
    /// Runs its action.
    Runs(A),
}

/// One flag, as pflag declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Flag {
    pub(crate) name: &'static str,
    /// The help's line for it.
    pub(crate) usage: String,
    pub(crate) kind: FlagKind,
}

/// What a flag takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlagKind {
    /// A string: `--name value` or `--name=value`, else `default`.
    Text { default: &'static str },
    /// A bool: set by `--name` (or `--name=<bool>`), and by its one-letter
    /// shorthand, alone or in a cluster (`-hv`), when it has one.
    Switch { shorthand: Option<u8> },
}

/// How a command line reads.
#[derive(Debug)]
pub(crate) enum Reading<'t, A> {
    /// The found command runs: its action, its flags and the words that
    /// are no flag's.
    Run {
        action: &'t A,
        values: Values,
        args: Vec<String>,
    },
    /// The help of the command at the end of `path` (the root first).
    Help(Vec<&'t Spec<A>>),
    /// The `help` command's words name no command: these words.
    UnknownTopic(Vec<String>),
    /// The root's `--version`.
    Version,
    /// The words do not read: why, and the flags set before it.
    Failed { error: Usage, values: Values },
}

/// Why a command line does not read, in what cobra's and pflag's errors
/// name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Usage {
    /// `--name`, a flag the command does not take: its name, any `=value`
    /// dropped.
    UnknownFlag { name: String },
    /// A shorthand the command does not take: its byte (pflag reads the
    /// cluster a byte at a time), and the cluster from it on.
    UnknownShorthand { shorthand: u8, cluster: String },
    /// A text flag last, with no value: the word as written.
    NeedsArgument { word: String },
    /// `---x` or `--=x`: the word.
    BadSyntax { word: String },
    /// A switch given a value that is no bool: the value, and the flag as
    /// pflag names it (`-h, --help`).
    NotABool { value: String, flag: String },
    /// A word at the root that names no command: the word, the root's
    /// name, and the commands it may have meant, in the order added.
    UnknownCommand {
        command: String,
        program: String,
        suggestions: Vec<String>,
    },
}

/// The flags a parse set, and the command's flags' defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Values {}

impl Values {
    /// The value given to the root's own flag `name`, if a word set it:
    /// what cobra's `Explicit(root)` reads. A command that shadows it with
    /// one of its own leaves it unset.
    pub(crate) fn on_root(&self, name: &str) -> Option<&str> {
        let _ = name;
        todo!("guard-cli: a root flag's value")
    }

    /// The text flag `name`'s value: the last word that set it, else its
    /// default.
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        let _ = name;
        todo!("guard-cli: a text flag's value")
    }
}

/// Read `words` (the program's name not among them) against the tree at
/// `root`, as cobra and pflag read them.
pub(crate) fn read<'t, A>(root: &'t Spec<A>, words: &[String]) -> Reading<'t, A> {
    let _ = (root, words);
    todo!("guard-cli: the command line, as cobra reads it")
}

#[cfg(test)]
#[path = "cobra.test.rs"]
mod tests;
