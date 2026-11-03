//! What a program word names: its last path element ([`base_name`]), and
//! the dialect it is itself when it is a shell ([`Shell::of_program`]).

use crate::Shell;

/// The last element of a slash-separated path, as Go's `path.Base` takes
/// it: trailing slashes dropped first; `"/"` for a path of slashes only;
/// `"."` for the empty path. A backslash is no separator here.
pub fn base_name(path: &str) -> &str {
    let _ = path;
    unimplemented!("S2 red")
}

impl Shell {
    /// The dialect `program` (a command's `argv[0]`) itself interprets,
    /// when it is a shell binary (Go's `shellForProgram`): its last path
    /// element, a backslash also a separator, lowercased as Go lowercases,
    /// a trailing `.exe` dropped. `ksh` and `ksh93` are bash (AT&T ksh93's
    /// process substitution and C-style `for` are what mksh refuses);
    /// `powershell` is pwsh.
    ///
    /// This answers which dialect an argv interprets, not which dialect a
    /// host's shell is; the two tables are free to differ.
    pub fn of_program(program: &str) -> Option<Shell> {
        let _ = program;
        unimplemented!("S2 red")
    }
}

#[cfg(test)]
#[path = "program.test.rs"]
mod tests;
