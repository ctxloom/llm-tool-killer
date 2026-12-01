//! The config verbs through the command line: formats, exits, envelopes.

use std::ffi::OsString;

use coded_diagnostic::Diagnostic;
use guard_ports::config::{ConfigSource, Found};
use serde_json::Value;

use crate::{Context, Stdout};

enum Source {
    Nothing,
    Text(&'static str),
    Unreadable,
}

impl ConfigSource for Source {
    fn inspect(&self, _upgrade: bool) -> Result<Option<Found>, Box<dyn Diagnostic>> {
        match self {
            Source::Nothing => Ok(None),
            Source::Text(text) => Ok(Some(Found {
                path: "/w/.ltk.yaml".to_string(),
                upgraded: None,
                inspected: rules_config::inspect(text),
            })),
            Source::Unreadable => Err(Box::new(rules_config::ReadError::Unreadable {
                path: "/w/.ltk.yaml".to_string(),
                detail: "permission denied".to_string(),
            })),
        }
    }
}

struct Ran {
    code: u8,
    stdout: String,
    stderr: String,
}

fn catalog() -> presentation::Catalog {
    crate::catalog(&[
        command_rules::EN_US,
        rules_config::EN_US,
        guard_application::EN_US,
    ])
    .expect("the catalog")
}

fn ran(source: Source, args: &[&str], stdout: Stdout) -> Ran {
    let context = Context {
        program: "ltk",
        version: "0.1.0",
        lock_protocol: 1,
        stdout,
    };
    let catalog = catalog();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let words = std::iter::once("ltk")
        .chain(args.iter().copied())
        .map(OsString::from);
    let invocation = crate::parse(words, &context, &catalog, &mut out, &mut err)
        .unwrap_or_else(|code| panic!("the line parses (exit {code})"));
    let code = crate::run_with(
        invocation,
        &context,
        &catalog,
        &crate::Wiring::reading(&source, &crate::config::NoConfig),
        &mut out,
        &mut err,
    );
    Ran {
        code,
        stdout: String::from_utf8(out).expect("utf-8"),
        stderr: String::from_utf8(err).expect("utf-8"),
    }
}

const BAD: &str = "schema_version: 2\nbogus: 1\n";
const GOOD: &str = "rules:\n  - id: a\n    message: no\n    match: {command: [git, push]}\n";

#[test]
fn test_show_in_json_is_the_answer_and_exits_0() {
    let ran = ran(
        Source::Text(GOOD),
        &["config", "show", "--format", "json"],
        Stdout::Terminal,
    );
    assert_eq!(ran.code, 0);
    let answer: Value = serde_json::from_str(&ran.stdout).expect("json");
    assert_eq!(answer["format"], 1);
    assert_eq!(answer["rules"][0]["id"], "a");
    assert_eq!(ran.stderr, "");
}

#[test]
fn test_with_no_config_show_says_so_in_both_formats() {
    let json = ran(
        Source::Nothing,
        &["config", "show", "--format", "json"],
        Stdout::Terminal,
    );
    let answer: Value = serde_json::from_str(&json.stdout).expect("json");
    assert_eq!(answer["gating"], false);
    assert_eq!(answer["config_path"], Value::Null);
    let text = ran(
        Source::Nothing,
        &["config", "show", "--format", "text"],
        Stdout::Redirected,
    );
    assert_eq!(
        text.stdout,
        "no rules config found; nothing is being gated\n"
    );
    assert_eq!((json.code, text.code), (0, 0));
}

#[test]
fn test_the_format_follows_the_terminal_when_not_asked() {
    let off = ran(Source::Text(GOOD), &["config", "show"], Stdout::Redirected);
    assert!(off.stdout.starts_with('{'), "{}", off.stdout);
    let on = ran(Source::Text(GOOD), &["config", "show"], Stdout::Terminal);
    assert!(
        on.stdout.starts_with("config: /w/.ltk.yaml"),
        "{}",
        on.stdout
    );
}

#[test]
fn test_validate_of_a_bad_config_prints_its_answer_and_exits_48() {
    let ran = ran(
        Source::Text(BAD),
        &["config", "validate", "--format", "json"],
        Stdout::Terminal,
    );
    assert_eq!(ran.code, 48);
    let answer: Value = serde_json::from_str(&ran.stdout).expect("json");
    assert_eq!(answer["valid"], false);
    assert_eq!(answer["problems"][0]["code"], "rules-config-unknown-key");
    assert_eq!(ran.stderr, "");
}

#[test]
fn test_validate_of_a_good_config_exits_0() {
    let ran = ran(
        Source::Text(GOOD),
        &["config", "validate", "--format", "json"],
        Stdout::Terminal,
    );
    assert_eq!(ran.code, 0);
    let answer: Value = serde_json::from_str(&ran.stdout).expect("json");
    assert_eq!(answer["valid"], true);
}

#[test]
fn test_validate_in_text_says_each_problem_on_a_line_with_its_fix() {
    let ran = ran(
        Source::Text(BAD),
        &["config", "validate", "--format", "text"],
        Stdout::Redirected,
    );
    assert_eq!(ran.code, 48);
    assert!(
        ran.stdout
            .starts_with("/w/.ltk.yaml:2:1: rules-config-unknown-key: "),
        "{}",
        ran.stdout
    );
    assert!(ran
        .stdout
        .contains("\n  fix: Check the spelling of `bogus`"));
    assert!(ran.stdout.ends_with("1 problem(s)\n"));
}

#[test]
fn test_show_of_a_bad_config_is_a_refusal_envelope_with_its_fix() {
    let ran = ran(
        Source::Text(BAD),
        &["config", "show", "--format", "json"],
        Stdout::Terminal,
    );
    assert_eq!(ran.code, 48);
    assert_eq!(ran.stdout, "");
    let envelope: Value = serde_json::from_str(&ran.stderr).expect("json");
    assert_eq!(envelope["code"], "guard-application-config-invalid");
    assert_eq!(envelope["args"]["count"], 1);
    assert!(envelope["message"]
        .as_str()
        .expect("a message")
        .contains("/w/.ltk.yaml"));
    assert!(envelope["fix"]
        .as_str()
        .expect("a fix")
        .contains("config validate"));
}

#[test]
fn test_an_unreadable_config_is_a_failure_exit_32() {
    for verb in ["show", "validate"] {
        let ran = ran(
            Source::Unreadable,
            &["config", verb, "--format", "json"],
            Stdout::Terminal,
        );
        assert_eq!(ran.code, 32);
        let envelope: Value = serde_json::from_str(&ran.stderr).expect("json");
        assert_eq!(envelope["code"], "rules-config-unreadable");
    }
}

#[test]
fn test_a_format_the_config_verbs_do_not_speak_is_refused_exit_48() {
    for format in ["yaml", "toml", "markdown"] {
        let ran = ran(
            Source::Nothing,
            &["config", "show", "--format", format],
            Stdout::Redirected,
        );
        assert_eq!(ran.code, 48, "{format}");
        let envelope: Value = serde_json::from_str(&ran.stderr).expect("json");
        assert_eq!(envelope["code"], "guard-cli-config-format");
        assert_eq!(ran.stdout, "");
    }
    let text = ran(
        Source::Nothing,
        &["config", "show", "--format", "yaml"],
        Stdout::Terminal,
    );
    assert!(text
        .stderr
        .starts_with("ltk: the config commands answer in text or json"));
}
