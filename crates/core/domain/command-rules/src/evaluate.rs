//! A config's rules decided over a command graph ([`Config::evaluate`])
//! or a file edit's path ([`Config::evaluate_path`]), as Go's `Evaluate`
//! and `EvaluatePath` decide.

use command_graph::Script;

use crate::{Config, Confirm};

/// What a config decides of a command line or a file edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    /// No enabled rule denies it.
    Allow,
    Deny(Denial),
}

/// What a deny carries: the rule that fired and what it says, and whether
/// a repeat inside a window lifts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    pub rule_id: String,
    /// The rule's message, as written.
    pub reason: String,
    /// The rule's suggested replacement, as written.
    pub suggest: String,
    /// A confirm rule's window and delay: the denial is lifted by a repeat
    /// of the same call inside the window, once the delay has passed.
    /// None for an enabled rule, whose denial nothing lifts.
    pub confirm: Option<Confirm>,
}

impl Config {
    /// Every command of `script`, nested ones included, decided in walk
    /// order against the command rules in file order. COMMAND order is the
    /// outer one: for each command the first enabled rule that matches
    /// decides it (an allow clears that command only, and the walk goes
    /// on), and the first deny ends the walk. So of two commands on one
    /// line that trip different denies, the earlier command's is the one
    /// reported, whatever the rules' order: `git push --force && rm x`
    /// reports the force-push rule even when the rm rule is written first.
    /// Rule order decides within one command, which is where an allow
    /// written above a broad deny does its work.
    ///
    /// Each command is matched in the dialect of the script that owns it
    /// (a `cmd /c` body nested in bash is cmd's), not the outer script's.
    pub fn evaluate(&self, script: &Script) -> Decision {
        let _ = script;
        unimplemented!("S2 red")
    }

    /// A file edit of `file` decided against the path rules in order: the
    /// first enabled rule that matches decides it. A path of nothing but
    /// whitespace is allowed. Mode, message and suggest act as a command
    /// rule's.
    pub fn evaluate_path(&self, file: &str) -> Decision {
        let _ = file;
        unimplemented!("S2 red")
    }
}

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod tests;
