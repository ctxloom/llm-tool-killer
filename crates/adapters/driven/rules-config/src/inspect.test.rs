//! The inspection of a config's text: every problem in it, where each is
//! and where each rule sits, held to what the one-refusal reader says of
//! the same text.

use std::path::Path;

use file_system::Fs;
use guard_ports::config::{Inspected, Span};

use super::inspect;

/// What a problem says of itself: code, rule id, path, line and column.
type Said = (String, Option<String>, String, u32, u32);

fn said(inspected: &Inspected) -> Vec<Said> {
    inspected
        .problems
        .iter()
        .map(|p| {
            (
                p.diagnostic.code().to_string(),
                p.rule_id.clone(),
                p.path.clone(),
                p.line,
                p.column,
            )
        })
        .collect()
}

fn s(text: &str) -> String {
    text.to_string()
}

const TWO_AND_A_PATH_RULE: &str = "schema_version: 1\nrules:\n  - id: a\n    message: no\n    \
    match: {command: [git, push]}\n  - id: b\n    message: no\n    match: {command: [git, pull]}\n\
    path_rules:\n  - id: p\n    message: no\n    match:\n      path: ['*.rs']\n";

#[test]
fn test_a_valid_config_has_no_problems_and_its_rules_are_placed() {
    let inspected = inspect(TWO_AND_A_PATH_RULE);
    assert_eq!(said(&inspected), vec![]);
    assert_eq!(inspected.schema_version, Some(1));
    let config = inspected.config.expect("a valid config");
    assert_eq!((config.rules.len(), config.path_rules.len()), (2, 1));
    assert_eq!(
        inspected.spans.rules,
        vec![
            Span {
                start_line: 3,
                end_line: 5
            },
            Span {
                start_line: 6,
                end_line: 8
            }
        ]
    );
    assert_eq!(
        inspected.spans.path_rules,
        vec![Span {
            start_line: 10,
            end_line: 13
        }]
    );
}

#[test]
fn test_an_empty_document_is_valid_with_no_stamp() {
    let inspected = inspect("# nothing\n");
    assert_eq!(said(&inspected), vec![]);
    assert_eq!(inspected.schema_version, None);
    assert!(inspected.config.is_some());
}

#[test]
fn test_the_extensions_version_key_is_an_unknown_key_at_its_line() {
    let inspected = inspect("version: 1\nrules: []\n");
    assert_eq!(
        said(&inspected),
        vec![(s("rules-config-unknown-key"), None, s("version"), 1, 1)]
    );
    assert!(inspected.config.is_none());
}

#[test]
fn test_every_unknown_key_is_listed_at_its_own_place() {
    let yaml =
        "bogus: 1\ndefaults:\n  shel: bash\nrules:\n  - id: a\n    message: no\n    colour: \
                red\n    match:\n      command: [git]\n      args: [x]\n";
    assert_eq!(
        said(&inspect(yaml)),
        vec![
            (s("rules-config-unknown-key"), None, s("bogus"), 1, 1),
            (
                s("rules-config-unknown-key"),
                None,
                s("defaults.shel"),
                3,
                3
            ),
            (
                s("rules-config-unknown-key"),
                Some(s("a")),
                s("rules[0].colour"),
                7,
                5
            ),
            (
                s("rules-config-unknown-key"),
                Some(s("a")),
                s("rules[0].match.args"),
                10,
                7
            ),
        ]
    );
}

#[test]
fn test_a_scalar_match_command_is_a_removed_form_at_its_key() {
    let yaml = "rules:\n  - id: a\n    message: no\n    match:\n      command: git push\n";
    assert_eq!(
        said(&inspect(yaml)),
        vec![(
            s("command-rules-removed-scalar-command"),
            Some(s("a")),
            s("rules[0].match.command"),
            5,
            7
        )]
    );
}

#[test]
fn test_every_removed_form_is_listed_not_only_the_first() {
    let yaml = "rules:\n  - id: a\n    message: no\n    match:\n      command: [git]\n      \
                min_operands: 2\n  - id: b\n    message: no\n    match:\n      path: ['*.rs']\n";
    let codes: Vec<String> = said(&inspect(yaml)).into_iter().map(|p| p.0).collect();
    assert_eq!(
        codes,
        vec![
            "command-rules-removed-min-operands",
            "command-rules-removed-match-path"
        ]
    );
}

#[test]
fn test_a_string_match_path_is_a_decode_problem_with_its_line() {
    let yaml = "path_rules:\n  - id: p\n    message: no\n    match:\n      path: '*.rs'\n";
    let found = said(&inspect(yaml));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "rules-config-decode");
    assert_eq!(found[0].1.as_deref(), Some("p"));
    assert_eq!(found[0].2, "path_rules[0].match.path");
    assert_eq!(found[0].3, 5);
}

#[test]
fn test_the_stamp_is_judged_at_its_line() {
    assert_eq!(
        said(&inspect("rules: []\nschema_version: 2\n")),
        vec![(s("rules-config-too-new"), None, s("schema_version"), 2, 17)]
    );
    assert_eq!(
        said(&inspect("schema_version: 0\n")),
        vec![(s("rules-config-too-old"), None, s("schema_version"), 1, 17)]
    );
    assert_eq!(
        said(&inspect("schema_version: one\n")),
        vec![(
            s("rules-config-version-not-an-integer"),
            None,
            s("schema_version"),
            1,
            17
        )]
    );
}

#[test]
fn test_yaml_that_does_not_read_is_one_problem_at_the_readers_line() {
    let found = said(&inspect("rules: [\n  - id: a\n"));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "rules-config-yaml");
    assert!(found[0].3 >= 1);
}

#[test]
fn test_a_root_that_is_no_mapping_is_one_problem() {
    assert_eq!(
        said(&inspect("- a\n- b\n")),
        vec![(s("rules-config-root-not-a-mapping"), None, s(""), 1, 1)]
    );
}

#[test]
fn test_rule_problems_come_with_their_rule_id_path_and_place() {
    let yaml =
        "defaults:\n  shell: fish\nrules:\n  - id: a\n    action: block\n    message: no\n    \
                match: {command: [git]}\n  - id: b\n    match: {command: [git]}\n";
    assert_eq!(
        said(&inspect(yaml)),
        vec![
            (
                s("command-rules-invalid-shell"),
                None,
                s("defaults.shell"),
                2,
                10
            ),
            (
                s("command-rules-invalid-action"),
                Some(s("a")),
                s("rules[0].action"),
                5,
                13
            ),
            // The field is absent: the rule's own place stands for it.
            (
                s("command-rules-deny-unexplained"),
                Some(s("b")),
                s("rules[1].message"),
                8,
                5
            ),
        ]
    );
}

#[test]
fn test_a_config_with_a_problem_has_no_config_but_still_places_its_rules() {
    let inspected = inspect("rules:\n  - id: a\n    match: {command: [git]}\n");
    assert!(inspected.config.is_none());
    assert_eq!(
        inspected.spans.rules,
        vec![Span {
            start_line: 2,
            end_line: 3
        }]
    );
}

/// The corpus the reader is held to: every config case.
fn corpus() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/configs");
    let fs = file_system::Os::new(os::host(), &dir).expect("the fixtures dir");
    let mut names: Vec<String> = fs
        .read_dir(Path::new("."))
        .expect("the fixtures dir lists")
        .into_iter()
        .map(|entry| entry.name.to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let text = fs
                .read_to_string(Path::new(&name))
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, text)
        })
        .collect()
}

#[test]
fn test_inspection_agrees_with_the_one_refusal_reader_on_every_config_case() {
    let cases = corpus();
    assert!(cases.len() > 100, "the corpus is read");
    let mut disagreements = Vec::new();
    for (name, text) in cases {
        let read = crate::parse(None, &text);
        let inspected = inspect(&text);
        match (&read, inspected.problems.is_empty()) {
            (Ok(config), true) => {
                if inspected.config.as_ref() != Some(config) {
                    disagreements.push(format!("{name}: a different config"));
                }
            }
            (Err(_), false) => {}
            (Ok(_), false) => disagreements.push(format!("{name}: problems on a valid config")),
            (Err(e), true) => disagreements.push(format!("{name}: no problem; the reader: {e}")),
        }
    }
    assert_eq!(disagreements, Vec::<String>::new());
}
