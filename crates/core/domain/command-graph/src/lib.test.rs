//! The dialects' names, read exactly as Go's `ir.Shell.Valid` reads them.

use super::{Shell, UnknownShell};

#[test]
fn test_each_dialect_reads_back_from_its_name() {
    let names: Vec<&str> = Shell::ALL.iter().map(|s| s.name()).collect();
    assert_eq!(names, ["sh", "bash", "zsh", "mksh", "pwsh", "cmd"]);
    for shell in Shell::ALL {
        assert_eq!(shell.name().parse(), Ok(shell));
        assert_eq!(shell.to_string(), shell.name());
    }
}

#[test]
fn test_only_the_exact_names_are_dialects() {
    for name in ["Bash", "ksh", "fish", "", " bash"] {
        assert_eq!(
            name.parse::<Shell>(),
            Err(UnknownShell(name.to_string())),
            "{name:?}"
        );
    }
}
