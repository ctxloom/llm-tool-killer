//! The two answers: what each says of no config, a good one, a bad one and
//! one that cannot be read, and that each conforms to its committed schema.

use coded_diagnostic::Diagnostic;
use guard_ports::config::{ConfigSource, Found, Words};
use presentation::Catalog;
use serde_json::{json, Value};

use super::{show, validate};
use crate::schema_check::conforms;
use crate::Refused;

/// A config source holding a text, or nothing, or an unreadable file.
enum Source {
    Nothing,
    Text(&'static str),
    Unreadable,
}

impl ConfigSource for Source {
    fn inspect(
        &self,
        _explicit: Option<&str>,
        _upgrade: bool,
    ) -> Result<Option<Found>, Box<dyn Diagnostic>> {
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

struct Said(Catalog);

impl Words for Said {
    fn message(&self, d: &dyn Diagnostic) -> String {
        self.0.message(d)
    }

    fn fix(&self, d: &dyn Diagnostic) -> Option<String> {
        self.0.fix(d)
    }
}

fn words() -> Said {
    Said(
        Catalog::en_us(&[command_rules::EN_US, rules_config::EN_US, crate::EN_US])
            .expect("the catalog"),
    )
}

fn schema(text: &str) -> Value {
    serde_json::from_str(text).expect("a committed schema is JSON")
}

fn shown(source: &Source) -> Value {
    let answer = show(source, None, false).expect("an answer");
    let json = serde_json::to_value(&answer).expect("serializes");
    let schema = schema(crate::schema::CONFIG_SHOW);
    assert_eq!(conforms(&schema, &schema, &json), Ok(()), "{json:#}");
    json
}

fn validated(source: &Source) -> Value {
    let answer = validate(source, &words(), None, false).expect("an answer");
    let json = serde_json::to_value(&answer).expect("serializes");
    let schema = schema(crate::schema::CONFIG_VALIDATE);
    assert_eq!(conforms(&schema, &schema, &json), Ok(()), "{json:#}");
    json
}

const GOOD: &str = "schema_version: 1\ndefaults:\n  on_parse_error: deny\n  repeat_window_seconds: 20\nrules:\n  - id: \
    push\n    mode: confirm\n    message: no\n    match:\n      command: [git, push]\n      \
    args_any: ['--force']\n      shells: [bash]\npath_rules:\n  - id: vendor\n    action: \
    deny\n    message: vendored\n    match: {path: ['vendor/']}\n";

#[test]
fn test_with_no_config_show_says_nothing_is_gated() {
    assert_eq!(
        shown(&Source::Nothing),
        json!({"format": 1, "config_path": null, "gating": false})
    );
}

#[test]
fn test_show_gives_every_rule_effective_with_its_lines() {
    let answer = shown(&Source::Text(GOOD));
    assert_eq!(answer["config_path"], "/w/.ltk.yaml");
    assert_eq!(answer["gating"], true);
    assert_eq!(answer["schema_version"], 1);
    assert_eq!(
        answer["defaults"],
        json!({"shell": null, "on_parse_error": "deny", "repeat_window_seconds": 20,
               "repeat_delay_seconds": 0, "log_denials": false})
    );
    assert_eq!(
        answer["rules"][0],
        json!({
            "index": 0, "id": "push", "kind": "command",
            "match": {"command": ["git", "push"], "align": "subsequence", "args_any": ["--force"],
                      "args_all": [], "unless": [], "backgrounded": false, "shells": ["bash"]},
            "action": "deny", "mode": "confirm", "message": "no", "suggest": "",
            "window_seconds": 20, "delay_seconds": 0,
            "span": {"start_line": 6, "end_line": 12}
        })
    );
    assert_eq!(
        answer["path_rules"][0],
        json!({
            "index": 0, "id": "vendor", "kind": "path", "match": {"path": ["vendor/"]},
            "action": "deny", "mode": "enable", "message": "vendored", "suggest": "",
            "span": {"start_line": 14, "end_line": 17}
        })
    );
}

#[test]
fn test_an_unstamped_config_shows_a_null_schema_version() {
    let answer = shown(&Source::Text("rules: []\n"));
    assert_eq!(answer["schema_version"], Value::Null);
    assert_eq!(answer["rules"], json!([]));
    assert_eq!(answer["path_rules"], json!([]));
}

#[test]
fn test_a_config_with_problems_has_nothing_to_show() {
    let refused =
        show(&Source::Text("schema_version: 9\nrules: []\n"), None, false).expect_err("declined");
    let Refused::Declined(why) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(why.code(), "guard-application-config-invalid");
}

#[test]
fn test_a_config_that_cannot_be_read_fails() {
    let Refused::Failed(why) = show(&Source::Unreadable, None, false).expect_err("failed") else {
        panic!("declined");
    };
    assert_eq!(why.code(), "rules-config-unreadable");
    assert!(matches!(
        validate(&Source::Unreadable, &words(), None, false),
        Err(Refused::Failed(_))
    ));
}

#[test]
fn test_validate_of_a_good_config_and_of_none_is_valid() {
    for source in [Source::Text(GOOD), Source::Nothing] {
        let answer = validated(&source);
        assert_eq!(answer["valid"], true);
        assert_eq!(answer["problems"], json!([]));
    }
    assert_eq!(validated(&Source::Nothing)["config_path"], Value::Null);
}

#[test]
fn test_validate_lists_every_problem_with_code_place_and_fix() {
    let yaml =
        "schema_version: 2\nbogus: 1\nrules:\n  - id: a\n    message: no\n    match:\n      \
                command: [git]\n      min_operands: 2\n";
    let answer = validated(&Source::Text(yaml));
    assert_eq!(answer["valid"], false);
    let problems = answer["problems"].as_array().expect("a list");
    assert_eq!(problems.len(), 2);
    assert_eq!(problems[0]["code"], "rules-config-unknown-key");
    assert_eq!(
        (problems[0]["line"].as_u64(), problems[0]["column"].as_u64()),
        (Some(2), Some(1))
    );
    assert!(problems[0]["fix"]
        .as_str()
        .expect("a fix")
        .contains("spelling"));
    assert_eq!(problems[1]["code"], "command-rules-removed-min-operands");
    assert_eq!(problems[1]["rule_id"], "a");
    assert_eq!(problems[1]["path"], "rules[0].match.min_operands");
    assert_eq!(problems[1]["line"], 8);
    assert!(problems[1]["fix"].as_str().expect("a fix").contains(".*"));
}

#[test]
fn test_the_committed_schemas_name_themselves() {
    for (text, title) in [
        (crate::schema::CONFIG_SHOW, "ltk config show --format json"),
        (
            crate::schema::CONFIG_VALIDATE,
            "ltk config validate --format json",
        ),
    ] {
        let schema = schema(text);
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert_eq!(schema["title"], title);
        assert!(schema["$id"]
            .as_str()
            .expect("an $id")
            .starts_with("https://"));
    }
}
