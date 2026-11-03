//! One command against one match, and one path against one path rule:
//! Go's tests of `matches` (bundle_test.go) ported, and the
//! classification under them (options, short clusters, the program's
//! names) pinned as Go's helpers have it.

use command_graph::{Job, Shell, SimpleCommand};

use crate::testing::{command, deny_rule, valid};
use crate::{Alignment, Background, CommandMatch, PathRule};

/// The match of one deny rule (Go's matchOf).
fn match_of(flow: &str) -> CommandMatch {
    valid(&deny_rule(flow)).rules.remove(0).matching
}

fn words(line: &str) -> SimpleCommand {
    let argv: Vec<&str> = line.split_whitespace().collect();
    command(&argv)
}

#[test]
fn test_bundled_short_flags_match_separate_ones() {
    let m = match_of("{ command: [rm], args_all: ['-r', '-f'] }");
    for (line, want) in [
        ("rm -rf x", true),
        ("rm -fr x", true),
        ("rm -r -f x", true),
        ("rm -r x", false),
        ("rm x", false),
    ] {
        assert_eq!(m.matches(Shell::Bash, &words(line)), want, "{line}");
    }
}

#[test]
fn test_bundling_is_posix_only() {
    let m = match_of("{ command: [x], args_any: ['-R'] }");
    let recurse = command(&["x", "-Recurse"]);
    assert!(!m.matches(Shell::Pwsh, &recurse));
    assert!(!m.matches(Shell::Cmd, &recurse));
    for shell in [Shell::Bash, Shell::Sh, Shell::Zsh, Shell::Mksh] {
        assert!(m.matches(shell, &recurse), "{shell}");
    }
}

#[test]
fn test_a_cluster_is_one_dash_and_letters_only() {
    let m = match_of("{ command: [x], args_any: ['-a'] }");
    for (arg, clustered) in [
        ("-ab", true),
        ("-ba", true),
        ("-a1", false),
        ("-ab-", false),
        ("--ab", false),
        ("-", false),
        // Unicode letters are letters (Go's unicode.IsLetter): a cluster.
        ("-\u{e9}a", true),
        ("-\u{1c5}a", true),
        // A letter number is no letter.
        ("-\u{216b}a", false),
        // A combining mark is no letter either.
        ("-\u{345}a", false),
    ] {
        assert_eq!(
            m.matches(Shell::Bash, &command(&["x", arg])),
            clustered,
            "{arg:?}"
        );
    }
}

#[test]
fn test_a_cluster_offers_each_letter_as_its_own_flag() {
    let m = match_of("{ command: [x], args_all: ['-\u{e9}', '-b'] }");
    assert!(m.matches(Shell::Bash, &command(&["x", "-\u{e9}b"])));
    // One letter of more than one byte is a cluster of itself.
    let one = match_of("{ command: [x], args_all: ['-\u{e9}'] }");
    assert!(one.matches(Shell::Bash, &command(&["x", "-\u{e9}"])));
}

#[test]
fn test_an_empty_match_matches_nothing() {
    let nothing = CommandMatch {
        command: Vec::new(),
        align: Alignment::Subsequence,
        args_any: Vec::new(),
        args_all: Vec::new(),
        unless: Vec::new(),
        backgrounded: Background::Either,
        shells: Vec::new(),
    };
    assert!(!nothing.matches(Shell::Bash, &command(&["anything"])));
    assert!(!nothing.matches(Shell::Bash, &SimpleCommand::default()));
}

#[test]
fn test_any_one_condition_is_a_condition() {
    for flow in [
        "{ args_any: ['-x'] }",
        "{ args_all: ['-x'] }",
        "{ command: [x] }",
    ] {
        assert!(
            match_of(flow).matches(Shell::Bash, &command(&["x", "-x"])),
            "{flow}"
        );
    }
}

#[test]
fn test_a_command_with_no_words_meets_no_command_pattern() {
    let m = match_of("{ command: ['.*'] }");
    assert!(!m.matches(Shell::Bash, &SimpleCommand::default()));
    assert!(m.matches(Shell::Bash, &command(&[""])));
}

#[test]
fn test_the_program_matches_as_written_or_by_its_basename() {
    let m = match_of("{ command: ['/usr/bin/git'] }");
    assert!(m.matches(Shell::Bash, &command(&["/usr/bin/git"])));
    let base = match_of("{ command: [git] }");
    assert!(base.matches(Shell::Bash, &command(&["/usr/bin/git"])));
    assert!(base.matches(Shell::Bash, &command(&["a/git/"])));
    // A POSIX backslash is no separator.
    assert!(!base.matches(Shell::Bash, &command(&[r"bin\git"])));
    assert!(base.matches(Shell::Cmd, &command(&[r"bin\git"])));
    // Under cmd and pwsh both spellings are lowered and lose .exe.
    let written = match_of("{ command: ['c:\\\\tools\\\\git'] }");
    assert!(written.matches(Shell::Pwsh, &command(&[r"C:\Tools\Git.exe"])));
}

#[test]
fn test_an_option_is_a_dash_and_under_cmd_a_slash() {
    let m = match_of("{ command: [x, '.*'], align: subsequence }");
    for (shell, arg, operand) in [
        (Shell::Bash, "-a", false),
        (Shell::Bash, "--a", false),
        (Shell::Bash, "-", true),
        (Shell::Bash, "", true),
        (Shell::Bash, "/a", true),
        (Shell::Cmd, "/a", false),
        (Shell::Cmd, "-a", false),
        (Shell::Cmd, "/", false),
        (Shell::Pwsh, "/a", true),
        (Shell::Pwsh, "-Force", false),
    ] {
        assert_eq!(
            m.matches(shell, &command(&["x", arg])),
            operand,
            "{shell} {arg:?}"
        );
    }
}

#[test]
fn test_exact_needs_no_more_operands_and_no_option() {
    let config = valid(
        "rules:\n  - id: a\n    action: allow\n    match: { command: [git, log], align: exact }\n",
    );
    let m = &config.rules[0].matching;
    assert!(m.matches(Shell::Bash, &command(&["git", "log"])));
    assert!(!m.matches(Shell::Bash, &command(&["git", "log", "x"])));
    assert!(!m.matches(Shell::Bash, &command(&["git", "log", "--oneline"])));
    assert!(!m.matches(Shell::Bash, &command(&["git", "--no-pager", "log"])));
    assert!(!m.matches(Shell::Bash, &command(&["git"])));
}

#[test]
fn test_shells_are_the_owners_and_flags_the_programs() {
    let m = match_of("{ command: [bash], args_any: ['-c'], shells: [cmd] }");
    // Owned by cmd: the program, bash, classifies its own flags as POSIX
    // clusters, so -xc carries -c.
    assert!(m.matches(Shell::Cmd, &command(&["bash", "-xc", "x"])));
    assert!(!m.matches(Shell::Bash, &command(&["bash", "-xc", "x"])));
    // pwsh run from bash: its -Command is no cluster.
    let pwsh = match_of("{ command: [pwsh], args_any: ['-C'] }");
    assert!(!pwsh.matches(Shell::Bash, &command(&["pwsh", "-Command", "x"])));
    // cmd run from bash: its /c is an option, not an operand.
    let cmd = match_of("{ command: [cmd, '/c'] }");
    assert!(!cmd.matches(Shell::Bash, &command(&["cmd", "/c", "dir"])));
    assert!(!cmd.matches(Shell::Bash, &command(&["git", "/c"])));
}

#[test]
fn test_backgrounded_is_a_trailing_ampersand_or_a_detach_program() {
    let m = match_of("{ backgrounded: true }");
    let mut detached = command(&["just", "test"]);
    detached.job = Job::Background;
    assert!(m.matches(Shell::Bash, &detached));
    assert!(!m.matches(Shell::Bash, &command(&["just", "test"])));
    for program in ["nohup", "setsid", "disown", "/usr/bin/nohup"] {
        assert!(
            m.matches(Shell::Bash, &command(&[program, "x"])),
            "{program}"
        );
    }
    // The program is named as its own dialect resolves it.
    assert!(!m.matches(Shell::Bash, &command(&["NOHUP", "x"])));
    assert!(m.matches(Shell::Pwsh, &command(&["NOHUP.exe", "x"])));
}

fn path_rule(patterns: &[&str]) -> PathRule {
    let quoted: Vec<String> = patterns.iter().map(|p| go_text::quote(p)).collect();
    valid(&format!(
        "path_rules:\n  - id: p\n    match: {{ path: [{}] }}\n    message: m\n",
        quoted.join(", ")
    ))
    .path_rules
    .remove(0)
}

#[test]
fn test_a_path_is_trimmed_and_slashed_before_it_is_matched() {
    let rule = path_rule(&["VERSION", "dist/*"]);
    assert!(rule.matches_path(" VERSION\t"));
    assert!(rule.matches_path(r"dist\x"));
    assert!(!rule.matches_path(""));
    assert!(!rule.matches_path(" "));
}

#[test]
fn test_a_glob_is_tried_three_ways() {
    // The basename.
    assert!(path_rule(&["*.lock"]).matches_path("/a/b/go.lock"));
    // The whole path.
    assert!(path_rule(&["/etc/*"]).matches_path("/etc/passwd"));
    // `**/` and the glob.
    assert!(path_rule(&["dist/*"]).matches_path("/p/dist/x"));
    assert!(!path_rule(&["dist/*"]).matches_path("/p/dist/x/y"));
}
