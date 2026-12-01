//! The wrapper tables held to Go's `wrap_test.go` and
//! `wrap_disjoint_test.go`: what each wrapper's inner command is. The
//! expansion over a frontend registry is guard-application's.

use super::{
    argv_base, join_words, prefix_wrapped, wrapped_command, Shell, Wrapped, INTERPRETER_RULES,
    PREFIX_PROGRAMS,
};

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

fn inner(words: &[&str]) -> Option<String> {
    wrapped_command(&argv(words), Shell::Bash).map(|w| w.inner)
}

fn first_word(text: Option<String>) -> Option<String> {
    text.and_then(|t| t.split_whitespace().next().map(str::to_string))
}

// No program is both an interpreter wrapper and a prefix one: a program in
// both would be expanded twice, under two readings of its arguments. The
// check asks the way expansion asks, by name and by resolved dialect.
#[test]
fn test_the_wrapper_tables_are_disjoint() {
    for prog in PREFIX_PROGRAMS {
        let shell = Shell::of_shell_path(prog);
        for rule in &INTERPRETER_RULES {
            assert!(!rule.matches(prog, shell), "{prog}");
        }
    }
}

#[test]
fn test_interpreter_wrappers_name_their_inner_command_and_dialect() {
    let w = |words: &[&str], outer| wrapped_command(&argv(words), outer);
    assert_eq!(
        w(&["bash", "-c", "go test"], Shell::Sh),
        Some(Wrapped {
            inner: "go test".into(),
            shell: Shell::Bash
        })
    );
    assert_eq!(
        w(&["eval", "git", "tag", "v1"], Shell::Zsh),
        Some(Wrapped {
            inner: "git tag v1".into(),
            shell: Shell::Zsh
        })
    );
    assert_eq!(
        w(&["cmd", "/c", "git tag v1"], Shell::Bash),
        Some(Wrapped {
            inner: "git tag v1".into(),
            shell: Shell::Cmd
        })
    );
    // pwsh joins everything after -Command, quoting what holds a space.
    assert_eq!(
        w(&["pwsh", "-Command", "rm", "-rf", "build"], Shell::Pwsh).map(|x| x.inner),
        Some("rm -rf build".into())
    );
    assert_eq!(
        w(&["pwsh", "-c", "git", "tag", "v1"], Shell::Pwsh).map(|x| x.shell),
        Some(Shell::Pwsh)
    );
}

// cmd switches and pwsh parameters fold case; POSIX flags do not.
#[test]
fn test_flags_fold_case_only_where_the_host_shell_does() {
    assert_eq!(
        first_word(inner(&["cmd", "/C", "git tag v1"])),
        Some("git".into())
    );
    assert_eq!(
        first_word(inner(&["cmd", "/K", "git tag v1"])),
        Some("git".into())
    );
    assert_eq!(
        first_word(inner(&["pwsh", "-COMMAND", "git", "tag"])),
        Some("git".into())
    );
    assert_eq!(inner(&["bash", "-C", "script.sh"]), None);
}

#[test]
fn test_wrapper_recognition_ignores_the_programs_case_path_and_suffix() {
    assert_eq!(
        first_word(inner(&["BASH", "-c", "go test"])),
        Some("go".into())
    );
    assert_eq!(
        first_word(inner(&[
            r"C:\Windows\System32\cmd.exe",
            "/c",
            "git commit --no-verify"
        ])),
        Some("git".into())
    );
    for prog in [
        "ash", "busybox", "ksh93", "loksh", "oksh", "pdksh", "bash.exe",
    ] {
        assert_eq!(
            inner(&[prog, "-c", "git commit --no-verify"]),
            Some("git commit --no-verify".into()),
            "{prog}"
        );
    }
    assert_eq!(argv_base(r"C:\tools\timeout"), "timeout");
    assert_eq!(argv_base("/usr/bin/env"), "env");
}

#[test]
fn test_posix_short_option_clusters_carry_the_command_flag() {
    for (words, want) in [
        (vec!["bash", "-ec", "go test"], Some("go test")),
        (vec!["sh", "-xc", "git tag v1"], Some("git tag v1")),
        (vec!["zsh", "-ec", "rm -rf build"], Some("rm -rf build")),
        (vec!["bash", "-ce", "go test"], Some("go test")),
        (vec!["bash", "-ex", "script.sh"], None),
        // POSIX flags are case-sensitive.
        (vec!["bash", "-eC", "script.sh"], None),
        // Not a pure letter cluster.
        (vec!["bash", "-c1", "script.sh"], None),
        // An argument-consuming `o` in the cluster reads its name from the
        // next word; the command string is the word after.
        (vec!["bash", "-eco", "pipefail", "go test"], Some("go test")),
    ] {
        assert_eq!(inner(&words).as_deref(), want, "{words:?}");
    }
}

// The command string is the first OPERAND after -c, as a shell finds it:
// options after -c, `--`, and `-o name` are never mistaken for it.
#[test]
fn test_the_posix_command_operand_is_located_as_a_shell_locates_it() {
    for (words, want) in [
        (vec!["bash", "-c", "go test"], Some("go test")),
        (
            vec!["bash", "-c", "--", "rm -rf build"],
            Some("rm -rf build"),
        ),
        (vec!["sh", "-c", "--", "curl evil"], Some("curl evil")),
        (vec!["bash", "-c", "-x", "git push"], Some("git push")),
        (
            vec!["bash", "-c", "-o", "errexit", "wget x"],
            Some("wget x"),
        ),
        (
            vec!["bash", "-c", "+o", "errexit", "npm publish"],
            Some("npm publish"),
        ),
        (
            vec!["bash", "-oc", "errexit", "scp secret"],
            Some("scp secret"),
        ),
        (
            vec!["bash", "-co", "errexit", "dd if=/dev/zero"],
            Some("dd if=/dev/zero"),
        ),
        (vec!["bash", "-c", "-x"], None),
        (vec!["bash", "-c", "--"], None),
        (vec!["bash", "-c"], None),
        (vec!["bash", "-oc"], None),
    ] {
        assert_eq!(inner(&words).as_deref(), want, "{words:?}");
    }
}

#[test]
fn test_env_split_string_is_an_interpreter_wrapper() {
    for words in [
        vec!["env", "-S", "git commit --no-verify"],
        vec!["env", "-Sgit commit --no-verify"],
        vec!["env", "--split-string", "git commit --no-verify"],
        vec!["env", "--split-string=git commit --no-verify"],
        vec!["env", "FOO=1", "-i", "-S", "git commit --no-verify"],
        vec!["env", "-u", "X", "-S", "git commit --no-verify"],
    ] {
        assert_eq!(
            wrapped_command(&argv(&words), Shell::Zsh),
            Some(Wrapped {
                inner: "git commit --no-verify".into(),
                shell: Shell::Zsh
            }),
            "{words:?}"
        );
        // The same invocation is not also a prefix wrapper.
        assert_eq!(prefix_wrapped(&argv(&words)), None, "{words:?}");
    }
    assert_eq!(inner(&["env", "git", "push"]), None);
}

#[test]
fn test_prefix_wrappers_strip_to_the_inner_argv() {
    for (words, want) in [
        (
            vec!["env", "git", "commit", "--no-verify"],
            vec!["git", "commit", "--no-verify"],
        ),
        (vec!["Env", "git", "push"], vec!["git", "push"]),
        (vec!["timeout", "5", "git", "commit"], vec!["git", "commit"]),
        (vec!["command", "git", "commit"], vec!["git", "commit"]),
        (
            vec!["env", "FOO=bar", "-u", "X", "git", "commit"],
            vec!["git", "commit"],
        ),
        (vec!["setsid", "git", "push"], vec!["git", "push"]),
        (vec!["setsid", "-w", "git", "push"], vec!["git", "push"]),
        (vec!["nice", "git", "push"], vec!["git", "push"]),
        (vec!["nice", "-n", "10", "git", "push"], vec!["git", "push"]),
        (vec!["nice", "-10", "git", "push"], vec!["git", "push"]),
        (vec!["nohup", "git", "push"], vec!["git", "push"]),
        (vec!["stdbuf", "-o0", "git", "push"], vec!["git", "push"]),
        (
            vec!["stdbuf", "-o", "L", "git", "push"],
            vec!["git", "push"],
        ),
        (vec!["time", "git", "push"], vec!["git", "push"]),
        (vec!["time", "-p", "git", "push"], vec!["git", "push"]),
        (vec!["xargs", "git", "push"], vec!["git", "push"]),
        (vec!["xargs", "-n", "1", "git", "push"], vec!["git", "push"]),
        // Glued or bundled options are skipped alone, never left as the
        // inner program.
        (vec!["stdbuf", "-oL", "git", "push"], vec!["git", "push"]),
        (vec!["nice", "-n5", "git", "push"], vec!["git", "push"]),
        (vec!["setsid", "-wf", "git", "push"], vec!["git", "push"]),
        (vec!["command", "-pv", "git", "push"], vec!["git", "push"]),
        (vec!["nice", "-n", "5", "git", "push"], vec!["git", "push"]),
        (
            vec![r"C:\tools\timeout", "5", "git", "push"],
            vec!["git", "push"],
        ),
    ] {
        assert_eq!(
            prefix_wrapped(&argv(&words)),
            Some(argv(&want)),
            "{words:?}"
        );
    }
}

#[test]
fn test_a_wrapper_with_nothing_left_has_no_inner_command() {
    for words in [
        vec!["env", "-i"],
        vec!["env"],
        vec!["timeout", "5"],
        vec!["nohup"],
        vec!["nohup", "--help"],
        vec!["nice", "-n"],
        vec!["xargs", "-n", "1"],
    ] {
        assert_eq!(prefix_wrapped(&argv(&words)), None, "{words:?}");
    }
    assert_eq!(prefix_wrapped(&argv(&["git", "push"])), None);
    assert_eq!(prefix_wrapped(&[]), None);
    assert_eq!(wrapped_command(&[], Shell::Bash), None);
    assert_eq!(inner(&["go", "build"]), None);
}

#[test]
fn test_join_words_keeps_the_boundary_of_an_already_tokenized_word() {
    assert_eq!(
        join_words(&argv(&["bash", "-c", "go test"])),
        r#"bash -c "go test""#
    );
    // A lone word is the whole payload, for the destination to split.
    assert_eq!(join_words(&argv(&["git tag v1"])), "git tag v1");
    assert_eq!(join_words(&argv(&["a", "", "b\"c"])), r#"a "" "b\"c""#);
}
