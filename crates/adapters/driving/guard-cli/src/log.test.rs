//! `ltk log` over a log held in memory: what it reads, in each format, and
//! how it refuses a time that is none.

use std::cell::RefCell;
use std::path::Path;

use coded_diagnostic::Diagnostic;
use guard_application::schema::{conforms, LOG};
use guard_ports::DenialLog;
use serde_json::Value;

use crate::{catalog, parse, run, Command, Context, Stdout, Wiring};

struct Held(RefCell<Option<String>>);

impl DenialLog for Held {
    fn append(&self, _: &Path, _: &str) -> Result<(), Box<dyn Diagnostic>> {
        unreachable!("log reads")
    }

    fn read(&self, _: &Path) -> Result<Option<String>, Box<dyn Diagnostic>> {
        Ok(self.0.borrow().clone())
    }
}

struct NoSchemas;

impl crate::Schemas for NoSchemas {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        std::ops::RangeInclusive::new(1, 0)
    }

    fn render(&self, _: u32) -> Option<String> {
        None
    }
}

const LINES: &str = concat!(
    r#"{"time":"2023-11-14T22:13:20Z","rule_id":"no-go-test","kind":"command","decision":"deny","shell":"bash","command":"go test ./..."}"#,
    "\n",
    r#"{"time":"2023-11-16T00:00:00Z","rule_id":null,"kind":"path","decision":"deny","shell":null,"command":"Cargo.lock"}"#,
    "\n",
);

fn context(stdout: Stdout) -> Context {
    Context {
        program: "ltk",
        version: "0",
        lock_protocol: 2,
        stdout,
    }
}

fn ask(held: Option<&str>, args: &[&str], stdout: Stdout) -> (u8, String, String) {
    let context = context(stdout);
    let catalog = catalog(&[guard_application::EN_US, rules_config_en_us()]).expect("the catalog");
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    let invocation =
        parse(words, &context, &catalog, &mut Vec::new(), &mut Vec::new()).expect("a command");
    let log = Held(RefCell::new(held.map(str::to_string)));
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::testing::with_wiring(&NoSchemas, |wiring| {
        let wiring = Wiring {
            denials: &log,
            ..*wiring
        };
        run(invocation, &context, &wiring, &catalog, &mut out, &mut err)
    });
    (
        code,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

fn rules_config_en_us() -> presentation::Source {
    guard_application::EN_US
}

#[test]
fn test_the_flags_are_read_into_the_command() {
    let catalog = catalog(&[]).expect("the catalog");
    let context = context(Stdout::Redirected);
    let read = |args: &[&str]| {
        parse(
            std::iter::once("ltk".into()).chain(args.iter().map(Into::into)),
            &context,
            &catalog,
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .map(|invocation| invocation.command)
    };
    assert_eq!(
        read(&["log"]),
        Ok(Command::Log {
            since: None,
            config: None
        })
    );
    assert_eq!(
        read(&["log", "--since", "2026-12-01", "--config=c.yaml"]),
        Ok(Command::Log {
            since: Some("2026-12-01".to_string()),
            config: Some("c.yaml".to_string())
        })
    );
}

#[test]
fn test_the_denials_are_answered_in_json_by_the_committed_schema() {
    let (code, stdout, stderr) = ask(
        Some(LINES),
        &["log", "--format", "json"],
        Stdout::Redirected,
    );
    assert_eq!((code, stderr.as_str()), (0, ""));
    let answer: Value = serde_json::from_str(&stdout).expect("JSON");
    let schema: Value = serde_json::from_str(LOG).expect("a schema");
    assert_eq!(conforms(&schema, &answer), Ok(()), "{answer:#}");
    assert_eq!(answer["denials"].as_array().expect("denials").len(), 2);
    assert_eq!(answer["denials"][0]["rule_id"], "no-go-test");
    assert_eq!(answer["skipped"], 0);
}

#[test]
fn test_since_keeps_the_denials_from_that_time() {
    let (_, stdout, _) = ask(
        Some(LINES),
        &["log", "--since", "2023-11-15", "--format", "json"],
        Stdout::Redirected,
    );
    let answer: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(answer["denials"].as_array().expect("denials").len(), 1);
    assert_eq!(answer["denials"][0]["command"], "Cargo.lock");
}

#[test]
fn test_no_log_is_an_empty_list_not_a_failure() {
    let (code, stdout, _) = ask(None, &["log", "--format", "json"], Stdout::Redirected);
    assert_eq!(code, 0);
    let answer: Value = serde_json::from_str(&stdout).expect("JSON");
    let schema: Value = serde_json::from_str(LOG).expect("a schema");
    assert_eq!(conforms(&schema, &answer), Ok(()));
    assert_eq!(answer["denials"], serde_json::json!([]));
}

// On a terminal, a line for each denial.
#[test]
fn test_text_is_a_line_for_each_denial() {
    let (code, text, _) = ask(Some(LINES), &["log"], Stdout::Terminal);
    assert_eq!(code, 0);
    assert_eq!(
        text,
        "2023-11-14T22:13:20Z no-go-test command bash: go test ./...\n2023-11-16T00:00:00Z - path -: Cargo.lock\n"
    );
}

// A time that is none is refused before the log is read: exit 48, in the
// family's envelope, with how to write one.
#[test]
fn test_a_since_that_is_no_time_is_declined() {
    let (code, stdout, stderr) = ask(
        Some(LINES),
        &["log", "--since", "tomorrow", "--format", "json"],
        Stdout::Redirected,
    );
    assert_eq!((code, stdout.as_str()), (48, ""));
    let envelope: Value = serde_json::from_str(&stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-application-unknown-time");
    assert!(envelope["fix"]
        .as_str()
        .expect("a fix")
        .contains("2026-12-01"));
}

// It takes no word that is no flag's.
#[test]
fn test_it_takes_no_arguments() {
    let catalog = catalog(&[]).expect("the catalog");
    let parsed = parse(
        ["ltk", "log", "x"].map(Into::into),
        &context(Stdout::Redirected),
        &catalog,
        &mut Vec::new(),
        &mut Vec::new(),
    );
    assert_eq!(parsed.err(), Some(1));
}
