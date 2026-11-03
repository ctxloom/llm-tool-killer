//! A program word's last element and its own dialect, as Go's
//! `path.Base` and `shellForProgram` read them.

use super::base_name;
use crate::Shell;

#[test]
fn test_the_base_name_is_gos_path_base() {
    for (path, base) in [
        ("", "."),
        ("/", "/"),
        ("//", "/"),
        ("a", "a"),
        ("/usr/local/go/bin/go", "go"),
        ("a/b/", "b"),
        ("a/b//", "b"),
        ("./a", "a"),
        ("..", ".."),
        ("a/.", "."),
        (r"C:\Windows\cmd.exe", r"C:\Windows\cmd.exe"),
        ("\u{e9}/\u{fc}", "\u{fc}"),
    ] {
        assert_eq!(base_name(path), base, "{path:?}");
    }
}

#[test]
fn test_a_shell_binary_is_its_dialect() {
    for (program, shell) in [
        ("bash", Shell::Bash),
        ("sh", Shell::Sh),
        ("zsh", Shell::Zsh),
        ("mksh", Shell::Mksh),
        ("ksh", Shell::Bash),
        ("ksh93", Shell::Bash),
        ("pwsh", Shell::Pwsh),
        ("powershell", Shell::Pwsh),
        ("cmd", Shell::Cmd),
        ("/bin/bash", Shell::Bash),
        ("BASH", Shell::Bash),
        ("Cmd.EXE", Shell::Cmd),
        (r"C:\Windows\System32\cmd.exe", Shell::Cmd),
        (r"C:\Program Files\PowerShell\7\pwsh.exe", Shell::Pwsh),
        ("powershell.exe", Shell::Pwsh),
        ("KSH93.Exe", Shell::Bash),
    ] {
        assert_eq!(Shell::of_program(program), Some(shell), "{program:?}");
    }
}

#[test]
fn test_anything_else_is_no_dialect() {
    for program in [
        "",
        "git",
        "fish",
        "bash.exe.exe",
        "bash ",
        "dash",
        "ksh88",
        "cmd.com",
        "/",
        "\u{130}", // İ: Go lowers it to i, which is no shell either
    ] {
        assert_eq!(Shell::of_program(program), None, "{program:?}");
    }
    // A trailing slash is dropped before the base is taken, as Go's
    // path.Base drops it.
    assert_eq!(Shell::of_program("bin/sh/"), Some(Shell::Sh));
}
