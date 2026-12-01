//! The denial log: where it is, what a line holds (a masked, cut command),
//! when a denial is appended, that a failure to append changes nothing of
//! the decision, and the log read back.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use coded_diagnostic::Diagnostic;
use guard_ports::config::{Loaded, RulesSource, Submodules, Unloaded, Words};
use guard_ports::{Clock, DenialLog, Environment, Frontend, NoWrappers};
use posix_frontend::PosixFrontend;
use presentation::Catalog;
use serde_json::Value;

use super::{
    log_path, masked_and_cut, parse_time, read_log, rfc3339, DenialRecord, Denials, COMMAND_CHARS,
};
use crate::{check, CheckRequest, Checked, Refused, Target, Wiring};

/// A token that looks random, 40 characters, in pieces so no scanner reads
/// the test as a leak.
fn secret() -> String {
    ["Zk3Qx9Lp2V", "b7Nm4Rt8Yc", "1Wd6Hf5Js0", "Ga3Uo9Ie2x"].concat()
}

// ------------------------------------------------------------------- where

#[test]
fn test_the_log_is_in_the_state_directory_of_the_config() {
    for (config, log) in [
        (None, ".ltk/denials.jsonl"),
        (Some(".ltk/config.yaml"), ".ltk/denials.jsonl"),
        (Some("/p/.ltk/config.yaml"), "/p/.ltk/denials.jsonl"),
        (Some("/p/.ltk.yaml"), "/p/.ltk/denials.jsonl"),
        (Some("/p/rules/custom.yaml"), "/p/rules/.ltk/denials.jsonl"),
        (Some("custom.yaml"), ".ltk/denials.jsonl"),
    ] {
        assert_eq!(log_path(config), PathBuf::from(log), "{config:?}");
    }
}

// -------------------------------------------------------------------- time

#[test]
fn test_a_time_is_written_in_utc_to_the_second() {
    for (seconds, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (1_700_000_000, "2023-11-14T22:13:20Z"),
        (4_102_444_799, "2099-12-31T23:59:59Z"),
    ] {
        assert_eq!(rfc3339(seconds), text);
        assert_eq!(parse_time(text), Some(seconds), "{text}");
    }
}

#[test]
fn test_a_time_is_read_with_an_offset_or_as_a_date() {
    assert_eq!(parse_time("2023-11-14T22:13:20+00:00"), Some(1_700_000_000));
    assert_eq!(parse_time("2023-11-15T00:13:20+02:00"), Some(1_700_000_000));
    assert_eq!(parse_time("2023-11-14T17:13:20-05:00"), Some(1_700_000_000));
    assert_eq!(parse_time("2023-11-14"), Some(1_699_920_000));
    for bad in [
        "",
        "tomorrow",
        "2023-13-01",
        "2023-02-30",
        "2023-11-14T25:00:00Z",
        "2023-11-14T22:13:20",
        "1700000000",
    ] {
        assert_eq!(parse_time(bad), None, "{bad:?}");
    }
}

// ----------------------------------------------------------------- command

#[test]
fn test_a_secret_looking_token_is_masked_and_the_rest_kept() {
    let secret = secret();
    let masked = masked_and_cut(&format!("curl -H token={secret} https://example.com"));
    assert_eq!(masked, "curl -H token=[masked:40] https://example.com");
    assert!(!masked.contains("Zk3Qx9"));
}

#[test]
fn test_a_command_is_cut_at_200_characters_not_bytes_and_after_masking() {
    assert_eq!(COMMAND_CHARS, 200);
    let long = "\u{e9}".repeat(300);
    let cut = masked_and_cut(&long);
    assert_eq!(cut.chars().count(), 200);
    assert_eq!(masked_and_cut("ls -la"), "ls -la");
    // A secret that would straddle the cut is masked whole first, so no part
    // of it is recorded.
    let secret = secret();
    let text = format!("{} {secret}", "a".repeat(190));
    let cut = masked_and_cut(&text);
    assert!(!cut.contains("Zk3"), "{cut}");
    assert!(cut.chars().count() <= 200);
}

// ---------------------------------------------------------------- deciding

struct Rules(String);

impl RulesSource for Rules {
    fn load(&self, _explicit: Option<&str>, _upgrade: bool) -> Result<Loaded, Unloaded> {
        Ok(Loaded {
            path: Some("/w/.ltk/config.yaml".to_string()),
            config: rules_config::inspect(&self.0).config.expect("a config"),
            generation: None,
            upgraded: None,
            note: None,
        })
    }
}

struct NoModules;

impl Submodules for NoModules {
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        Ok(Vec::new())
    }
}

#[derive(Clone)]
struct Env;

impl Environment for Env {
    fn var(&self, _name: &str) -> Option<String> {
        None
    }

    fn home_of(&self, _user: &str) -> Option<String> {
        None
    }
}

struct Said(Catalog);

impl Words for Said {
    fn message(&self, d: &dyn Diagnostic) -> String {
        self.0.message(d)
    }

    fn fix(&self, d: &dyn Diagnostic) -> Option<String> {
        self.0.fix(d)
    }
}

/// A log that keeps what is appended, or refuses it.
struct Memory {
    lines: RefCell<Vec<(PathBuf, String)>>,
    refuses: bool,
}

#[derive(Debug)]
struct Refusal;

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.code())
    }
}

impl Diagnostic for Refusal {
    fn code(&self) -> &str {
        "rules-config-no-config"
    }

    fn args(&self) -> Vec<(&str, coded_diagnostic::Arg)> {
        vec![(
            "searched",
            coded_diagnostic::Arg::Str("the disk".to_string()),
        )]
    }
}

impl DenialLog for Memory {
    fn append(&self, path: &Path, line: &str) -> Result<(), Box<dyn Diagnostic>> {
        if self.refuses {
            return Err(Box::new(Refusal));
        }
        self.lines
            .borrow_mut()
            .push((path.to_path_buf(), line.to_string()));
        Ok(())
    }

    fn read(&self, _path: &Path) -> Result<Option<String>, Box<dyn Diagnostic>> {
        let lines = self.lines.borrow();
        Ok((!lines.is_empty()).then(|| {
            lines
                .iter()
                .map(|(_, line)| format!("{line}\n"))
                .collect::<String>()
        }))
    }
}

fn memory(refuses: bool) -> Memory {
    Memory {
        lines: RefCell::new(Vec::new()),
        refuses,
    }
}

struct Fixed(u64);

impl Clock for Fixed {
    fn now_seconds(&self) -> u64 {
        self.0
    }
}

const RULES: &str = "rules:\n  - id: no-go-test\n    message: Use just.\n    match: {command: [go, test]}\npath_rules:\n  - id: no-lock\n    message: No lock edits.\n    match: {path: ['*.lock']}\n";

fn config(logging: Option<bool>, extra: &str) -> String {
    let defaults = match logging {
        Some(on) => format!("schema_version: 2\ndefaults:\n  log_denials: {on}\n{extra}"),
        None => format!("schema_version: 2\n{extra}"),
    };
    format!("{defaults}{RULES}")
}

fn decide(config: &str, log: &Memory, target: Target<'_>) -> Result<Checked, Refused> {
    let words = Said(
        Catalog::en_us(&[command_rules::EN_US, rules_config::EN_US, crate::EN_US])
            .expect("catalog"),
    );
    let posix = PosixFrontend::new(Env);
    let frontends: [&dyn Frontend; 1] = [&posix];
    let rules = Rules(config.to_string());
    let clock = Fixed(1_700_000_000);
    let wiring = Wiring {
        rules: &rules,
        submodules: &NoModules,
        frontends: &frontends,
        wrappers: &NoWrappers,
        environment: &Env,
        words: &words,
        denials: Some(Denials { log, clock: &clock }),
    };
    check(
        CheckRequest {
            target,
            config: None,
            shell: None,
            upgrade: false,
        },
        &wiring,
    )
}

fn lines(log: &Memory) -> Vec<Value> {
    log.lines
        .borrow()
        .iter()
        .map(|(_, line)| serde_json::from_str(line).expect("a JSON line"))
        .collect()
}

#[test]
fn test_with_logging_off_nothing_is_written() {
    for logging in [None, Some(false)] {
        let log = memory(false);
        let checked = decide(&config(logging, ""), &log, Target::Command("go test ./...")).unwrap();
        assert_eq!(checked.answer.decision, "deny");
        assert!(log.lines.borrow().is_empty(), "{logging:?}");
    }
}

#[test]
fn test_with_logging_on_each_denial_is_one_line() {
    let log = memory(false);
    let text = config(Some(true), "");
    decide(&text, &log, Target::Command("go test ./...")).unwrap();
    decide(&text, &log, Target::Command("go test -v")).unwrap();
    decide(&text, &log, Target::Path("Cargo.lock")).unwrap();
    // An allow is not a denial.
    decide(&text, &log, Target::Command("ls")).unwrap();
    decide(&text, &log, Target::Path("src/main.rs")).unwrap();
    let written = lines(&log);
    assert_eq!(written.len(), 3);
    assert_eq!(
        written[0],
        serde_json::json!({
            "time": "2023-11-14T22:13:20Z",
            "rule_id": "no-go-test",
            "kind": "command",
            "decision": "deny",
            "shell": "bash",
            "command": "go test ./...",
        })
    );
    assert_eq!(written[2]["kind"], "path");
    assert_eq!(written[2]["rule_id"], "no-lock");
    assert_eq!(written[2]["shell"], Value::Null);
    assert_eq!(written[2]["command"], "Cargo.lock");
    // Each line is where the config's state is.
    assert!(log
        .lines
        .borrow()
        .iter()
        .all(|(path, _)| path == Path::new("/w/.ltk/denials.jsonl")));
}

// A denial that no rule made (a command that could not be analyzed, under
// on_parse_error: deny) has no rule.
#[test]
fn test_a_denial_no_rule_made_has_no_rule_id() {
    let log = memory(false);
    let text = config(Some(true), "  on_parse_error: deny\n");
    let checked = decide(&text, &log, Target::Command("echo 'unterminated")).unwrap();
    assert_eq!(checked.answer.decision, "deny");
    let written = lines(&log);
    assert_eq!(written.len(), 1);
    assert_eq!(written[0]["rule_id"], Value::Null);
}

#[test]
fn test_the_command_in_the_log_is_masked() {
    let log = memory(false);
    let secret = secret();
    decide(
        &config(Some(true), ""),
        &log,
        Target::Command(&format!("go test -token={secret}")),
    )
    .unwrap();
    let line = log.lines.borrow()[0].1.clone();
    assert!(!line.contains(&secret), "{line}");
    assert_eq!(lines(&log)[0]["command"], "go test -token=[masked:40]");
}

// A log that cannot be written changes nothing of the answer, and says so
// once.
#[test]
fn test_a_failure_to_log_is_one_note_and_the_same_decision() {
    let text = config(Some(true), "");
    let target = Target::Command("go test ./...");
    let fine = decide(&text, &memory(false), target).unwrap();
    let failed = decide(&text, &memory(true), target).unwrap();
    assert_eq!(failed.answer.decision, fine.answer.decision);
    assert_eq!(failed.answer.message, fine.answer.message);
    assert_eq!(failed.answer.rule_id, fine.answer.rule_id);
    assert_eq!(failed.warnings.len(), fine.warnings.len() + 1);
    let note = failed.warnings.last().expect("a note");
    assert_eq!(note.code(), "guard-application-denial-not-logged");
}

// ---------------------------------------------------------------- reading

fn record(time: &str, rule: &str) -> String {
    serde_json::to_string(&DenialRecord {
        time: time.to_string(),
        rule_id: Some(rule.to_string()),
        kind: "command".to_string(),
        decision: "deny".to_string(),
        shell: Some("bash".to_string()),
        command: "go test".to_string(),
    })
    .unwrap()
}

fn log_of(lines: &[String]) -> Memory {
    let log = memory(false);
    for line in lines {
        log.append(Path::new("/w/.ltk/denials.jsonl"), line)
            .unwrap();
    }
    log
}

#[test]
fn test_the_log_is_read_back_in_order_with_what_is_no_denial_counted() {
    let log = log_of(&[
        record("2023-11-14T22:13:20Z", "a"),
        "not json".to_string(),
        record("2023-11-15T00:00:00Z", "b"),
        "{\"time\": 1}".to_string(),
    ]);
    let answer = read_log(&log, Some("/w/.ltk/config.yaml"), None).unwrap();
    assert_eq!(answer.format, 1);
    let ids: Vec<_> = answer
        .denials
        .iter()
        .map(|d| d.rule_id.clone().unwrap())
        .collect();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(answer.skipped, 2);
}

#[test]
fn test_since_keeps_the_denials_at_or_after_that_time() {
    let log = log_of(&[
        record("2023-11-14T22:13:20Z", "old"),
        record("2023-11-15T00:00:00Z", "edge"),
        record("2023-11-16T00:00:00Z", "new"),
    ]);
    let ids = |since: &str| -> Vec<String> {
        read_log(&log, None, Some(since))
            .unwrap()
            .denials
            .into_iter()
            .map(|d| d.rule_id.unwrap())
            .collect()
    };
    assert_eq!(ids("2023-11-15T00:00:00Z"), ["edge", "new"]);
    assert_eq!(ids("2023-11-15"), ["edge", "new"]);
    assert_eq!(ids("2024-01-01"), Vec::<String>::new());
    assert_eq!(ids("2000-01-01"), ["old", "edge", "new"]);
}

#[test]
fn test_no_log_is_an_empty_answer_and_a_bad_since_is_declined() {
    let answer = read_log(&memory(false), None, None).unwrap();
    assert_eq!((answer.denials.len(), answer.skipped), (0, 0));
    let Err(Refused::Declined(why)) = read_log(&memory(false), None, Some("tomorrow")) else {
        panic!("declined");
    };
    assert_eq!(why.code(), "guard-application-unknown-time");
}
