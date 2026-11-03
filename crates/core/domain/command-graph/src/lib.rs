//! The command graph: the IR every frontend lowers to, its walk, and the
//! wrapper recognition tables. S1 brings the dialects ([`Shell`]), which
//! the rule language names; the IR and its walk come with S2.

use std::fmt;
use std::str::FromStr;

/// A shell dialect a command can be written in (Go's `ir.Shell`), named
/// as a config writes it.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum Shell {
    Sh,
    Bash,
    Zsh,
    Mksh,
    Pwsh,
    Cmd,
}

impl Shell {
    /// Every dialect, in Go's order (`ir.KnownShells`).
    pub const ALL: [Shell; 6] = [
        Shell::Sh,
        Shell::Bash,
        Shell::Zsh,
        Shell::Mksh,
        Shell::Pwsh,
        Shell::Cmd,
    ];

    /// The dialect's name, as a config writes it.
    pub fn name(self) -> &'static str {
        match self {
            Shell::Sh => "sh",
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
            Shell::Mksh => "mksh",
            Shell::Pwsh => "pwsh",
            Shell::Cmd => "cmd",
        }
    }
}

impl fmt::Display for Shell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A name that is no dialect's: Go's `Valid` takes only the exact names.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownShell(pub String);

impl FromStr for Shell {
    type Err = UnknownShell;

    fn from_str(name: &str) -> Result<Shell, UnknownShell> {
        Shell::ALL
            .into_iter()
            .find(|shell| shell.name() == name)
            .ok_or_else(|| UnknownShell(name.to_string()))
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
