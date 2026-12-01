//! The dialect a `$SHELL` names (Go's `shellenv.ShellFromPath`).

use command_graph::Shell;

/// The dialect the shell at `path` is, by its file name: `/bin/zsh` is zsh,
/// `dash` is sh, `ksh` the bash that parses a superset of it. None for a
/// shell ltk has no dialect for (fish, nu, ...), and for an empty path.
pub fn shell_from_path(path: &str) -> Option<Shell> {
    let slashed = path.trim().replace('\\', "/");
    let base = slashed
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let name = base.strip_suffix(".exe").unwrap_or(&base);
    match name {
        "bash" | "ksh" | "ksh93" => Some(Shell::Bash),
        "zsh" => Some(Shell::Zsh),
        "sh" | "dash" | "ash" | "busybox" => Some(Shell::Sh),
        "mksh" | "loksh" | "oksh" | "pdksh" => Some(Shell::Mksh),
        "pwsh" | "powershell" => Some(Shell::Pwsh),
        "cmd" => Some(Shell::Cmd),
        _ => None,
    }
}

#[cfg(test)]
#[path = "shellenv.test.rs"]
mod tests;
