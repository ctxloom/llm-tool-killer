//! The cmd frontend held to Go's `cmd_test.go`.

use command_graph::{Connector, Script, Shell};
use guard_ports::Frontend;

use super::CmdFrontend;

fn parse(src: &str) -> Script {
    CmdFrontend::new()
        .parse(Shell::Cmd, src)
        .unwrap_or_else(|e| panic!("{src:?}: {}", e.reason))
}

fn programs(script: &Script) -> Vec<String> {
    script
        .commands()
        .iter()
        .map(|c| c.program().to_string())
        .collect()
}

fn argv(script: &Script) -> Vec<String> {
    script.pipelines[0].commands[0].argv.clone()
}

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| (*s).to_string()).collect()
}

fn connectors(script: &Script) -> Vec<Connector> {
    script.pipelines.iter().map(|p| p.connector).collect()
}

#[test]
fn test_a_simple_command_is_its_words() {
    let s = parse("git tag v1.0");
    assert_eq!(s.pipelines.len(), 1);
    assert_eq!(s.pipelines[0].commands.len(), 1);
    assert_eq!(argv(&s), words(&["git", "tag", "v1.0"]));
    assert_eq!(s.shell, Shell::Cmd);
}

#[test]
fn test_the_frontend_reads_cmd_alone() {
    assert_eq!(CmdFrontend::new().shells(), [Shell::Cmd]);
}

#[test]
fn test_sequence_operators_join_pipelines() {
    let s = parse("cd src & git tag v1 && echo ok || echo fail");
    assert_eq!(programs(&s), words(&["cd", "git", "echo", "echo"]));
    assert_eq!(
        connectors(&s),
        [
            Connector::First,
            Connector::Sequence,
            Connector::And,
            Connector::Or
        ]
    );
}

#[test]
fn test_a_pipe_joins_commands_of_one_pipeline() {
    let s = parse("dir | sort | more");
    assert_eq!(s.pipelines.len(), 1);
    assert_eq!(s.pipelines[0].commands.len(), 3);
}

#[test]
fn test_a_paren_group_is_flattened() {
    assert_eq!(
        programs(&parse("(echo a & git tag v1)")),
        words(&["echo", "git"])
    );
}

// The connector that joined a group to what came before stays on its first
// inner pipeline, as the shell frontend's group does: without it the `&&`
// of `echo a && (...)` vanishes and the group reads as unconditional.
#[test]
fn test_a_group_keeps_its_own_connector() {
    let s = parse("echo a && (echo b & echo c)");
    assert_eq!(
        connectors(&s),
        [Connector::First, Connector::And, Connector::Sequence]
    );
}

#[test]
fn test_a_quoted_argument_is_one_word_with_its_quotes_stripped() {
    let s = parse(r#"cmd /c "git tag v1""#);
    assert_eq!(argv(&s), words(&["cmd", "/c", "git tag v1"]));
}

// An unterminated quote keeps the rest of the line literal: that is what
// cmd.exe does (`&` `|` `(` `)` `<` `>` are not special while a quote is
// open), so `del` is no further command. Splitting would match rules
// against a command cmd.exe will not run.
#[test]
fn test_an_unterminated_quote_keeps_the_rest_of_the_line_literal() {
    let s = parse(r#"echo "hi & del /f /q important-file"#);
    assert_eq!(programs(&s), words(&["echo"]));
    assert_eq!(argv(&s), words(&["echo", "hi & del /f /q important-file"]));
}

#[test]
fn test_a_caret_makes_the_next_character_literal() {
    assert_eq!(argv(&parse("echo a^&b")), words(&["echo", "a&b"]));
}

// `^` at the end of a line is a continuation: the caret and the break both
// vanish. Escaping the newline into the word would leave argv[0] `git\n`,
// which no rule for `git push` matches though cmd.exe runs it.
#[test]
fn test_a_caret_at_the_end_of_a_line_is_a_continuation() {
    for (src, want) in [
        ("git^\n push --force", vec!["git", "push", "--force"]),
        ("ec^\nho hi", vec!["echo", "hi"]),
        ("git^\r\n push --force", vec!["git", "push", "--force"]),
    ] {
        let s = parse(src);
        assert_eq!(s.pipelines.len(), 1, "{src:?}: one command");
        assert_eq!(argv(&s), words(&want), "{src:?}");
    }
}

#[test]
fn test_a_trailing_caret_produces_nothing() {
    assert_eq!(argv(&parse("echo hi^")), words(&["echo", "hi"]));
}

#[test]
fn test_percent_variables_are_kept_literal() {
    assert_eq!(argv(&parse("echo %PATH%")), words(&["echo", "%PATH%"]));
}

// cmd expands every %VAR% when it READS the line, before running any part,
// so a same-line `set X=go& %X% test` runs the literal `%X% test`: keeping
// it literal is the same outcome, not a bypass.
#[test]
fn test_a_same_line_set_is_no_variable_indirection() {
    assert_eq!(
        programs(&parse("set X=go& %X% test")),
        words(&["set", "%X%"])
    );
}

#[test]
fn test_a_redirect_is_kept_off_argv() {
    let s = parse("dir > out.txt");
    let c = &s.pipelines[0].commands[0];
    assert_eq!(c.argv, words(&["dir"]));
    assert_eq!(c.redirects.len(), 1);
    assert_eq!(c.redirects[0].op, ">");
    assert_eq!(c.redirects[0].target, "out.txt");
}

#[test]
fn test_a_file_descriptor_redirect_is_not_an_argument() {
    let s = parse("dir 2>&1");
    assert_eq!(argv(&s), words(&["dir"]));
    assert_eq!(s.pipelines[0].commands[0].redirects[0].op, ">&");
}

// cmd reads exactly ONE digit before a redirection as its handle:
// `foo 123>out` runs foo with `12`, and `echo abc1>out` echoes `abc`.
#[test]
fn test_the_file_descriptor_prefix_is_one_digit() {
    for (src, want) in [
        ("foo 123>out", vec!["foo", "12"]),
        ("echo abc1>out", vec!["echo", "abc"]),
        ("dir 2>&1", vec!["dir"]),
        ("dir > out.txt", vec!["dir"]),
    ] {
        assert_eq!(argv(&parse(src)), words(&want), "{src:?}");
    }
}

// A stray `)` at the top, with no `(` before it, is a parse error, not a
// silent loss of everything after it: real cmd.exe has no grouping there
// and still runs `del`. What was understood before it is salvaged.
#[test]
fn test_an_unmatched_close_paren_is_a_parse_error_that_salvages_what_came_before() {
    let failure = CmdFrontend::new()
        .parse(Shell::Cmd, "echo hi) & del /f /q important-file")
        .expect_err("an unmatched paren");
    assert_eq!(programs(&failure.salvaged), words(&["echo"]));
    assert_eq!(failure.reason.code(), "cmd-frontend-unexpected-token");
}

#[test]
fn test_an_unclosed_group_is_closed_by_the_end() {
    assert_eq!(
        programs(&parse("(echo a & git tag v1")),
        words(&["echo", "git"])
    );
}

// A hostile line of parentheses must not exhaust the stack: groups nest on
// the parser's own, not the thread's.
#[test]
fn test_a_very_deep_group_nesting_is_parsed_without_overflow() {
    let src = format!("{}git push{}", "(".repeat(200_000), ")".repeat(200_000));
    assert_eq!(programs(&parse(&src)), words(&["git"]));
}

#[test]
fn test_non_ascii_words_survive_the_lexer() {
    assert_eq!(
        argv(&parse("echo h\u{e9}llo ^\u{e9}")),
        words(&["echo", "h\u{e9}llo", "\u{e9}"])
    );
}
