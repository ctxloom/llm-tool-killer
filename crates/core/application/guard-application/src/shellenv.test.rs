//! `$SHELL` read to a dialect as Go reads it.

use command_graph::Shell;

use super::shell_from_path;

#[test]
fn test_a_shell_is_named_by_its_file_name_whatever_the_path_or_case() {
    let cases = [
        ("/bin/bash", Some(Shell::Bash)),
        ("/usr/bin/zsh", Some(Shell::Zsh)),
        ("/bin/dash", Some(Shell::Sh)),
        ("busybox", Some(Shell::Sh)),
        ("/bin/mksh", Some(Shell::Mksh)),
        ("/usr/bin/ksh93", Some(Shell::Bash)),
        (
            "C:\\Program Files\\PowerShell\\7\\pwsh.exe",
            Some(Shell::Pwsh),
        ),
        ("C:\\Windows\\System32\\CMD.EXE", Some(Shell::Cmd)),
        ("  /bin/BASH  ", Some(Shell::Bash)),
        ("/usr/bin/fish", None),
        ("/usr/bin/nu", None),
        ("", None),
    ];
    for (path, shell) in cases {
        assert_eq!(shell_from_path(path), shell, "{path:?}");
    }
}
