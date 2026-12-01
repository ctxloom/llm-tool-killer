//! A config's problems, all of them, in the order the first-refusal
//! validation finds them.

use crate::document::Document;
use crate::{Config, Problem};

fn document(yaml: &str) -> Document {
    serde_saphyr::from_str::<Option<Document>>(yaml)
        .expect("the test's YAML decodes")
        .unwrap_or_default()
}

/// Where and what of every problem: `rules[0] "a" id`.
fn problems(yaml: &str) -> Vec<(String, Problem)> {
    Config::problems(&document(yaml))
        .into_iter()
        .map(|error| {
            let at = match error.at {
                crate::At::Rule {
                    list,
                    index,
                    id,
                    field,
                } => format!("{}[{index}] {id:?} {field}", list.key()),
                crate::At::Defaults { field } => format!("defaults.{field}"),
            };
            (at, error.problem)
        })
        .collect()
}

#[test]
fn test_a_valid_config_has_no_problems() {
    let yaml = "rules:\n  - id: a\n    message: no\n    match: {command: [git, push]}\n";
    assert_eq!(problems(yaml), vec![]);
    assert_eq!(problems(""), vec![]);
}

#[test]
fn test_each_rule_that_is_wrong_is_listed_not_only_the_first() {
    let yaml = "rules:\n  - id: a\n    match: {command: [git, push]}\n  - id: b\n    action: \
                block\n    message: no\n    match: {command: [git]}\npath_rules:\n  - id: c\n    \
                message: no\n    match: {path: []}\n";
    assert_eq!(
        problems(yaml),
        vec![
            (
                "rules[0] \"a\" message".to_string(),
                Problem::DenyUnexplained
            ),
            (
                "rules[1] \"b\" action".to_string(),
                Problem::InvalidAction {
                    value: "block".to_string()
                }
            ),
            (
                "path_rules[0] \"c\" match.path".to_string(),
                Problem::NoConditions
            ),
        ]
    );
}

#[test]
fn test_several_problems_in_one_rule_are_all_listed() {
    let yaml = "rules:\n  - id: a\n    mode: off\n    match:\n      command: [git, '-f']\n      \
                shells: [fish]\n      args_any: ['']\n";
    let found: Vec<String> = problems(yaml).into_iter().map(|(at, _)| at).collect();
    assert_eq!(
        found,
        vec![
            "rules[0] \"a\" mode",
            "rules[0] \"a\" match.shells",
            "rules[0] \"a\" match.args_any[0]",
            "rules[0] \"a\" match.command[1]",
        ]
    );
}

#[test]
fn test_defaults_and_seconds_problems_come_first() {
    let yaml = "defaults:\n  shell: fish\n  repeat_window_seconds: '010'\nrules:\n  - id: a\n    \
                message: no\n    match: {command: [git]}\n    delay_seconds: x\n";
    let found: Vec<String> = problems(yaml).into_iter().map(|(at, _)| at).collect();
    assert_eq!(
        found,
        vec![
            "defaults.repeat_window_seconds",
            "rules[0] \"a\" delay_seconds",
            "defaults.shell",
        ]
    );
}

#[test]
fn test_ids_missing_or_repeated_across_both_lists_are_listed() {
    let yaml =
        "rules:\n  - message: no\n    match: {command: [a]}\n  - id: x\n    message: no\n    \
                match: {command: [b]}\npath_rules:\n  - id: x\n    message: no\n    match: \
                {path: ['*.rs']}\n";
    assert_eq!(
        problems(yaml),
        vec![
            ("rules[0] \"\" id".to_string(), Problem::MissingId),
            ("path_rules[0] \"x\" id".to_string(), Problem::DuplicateId),
        ]
    );
}

#[test]
fn test_a_confirm_rule_with_no_window_and_a_late_delay_is_listed() {
    let yaml = "rules:\n  - id: a\n    mode: confirm\n    message: no\n    match: {command: [a]}\n  - \
                id: b\n    mode: confirm\n    window_seconds: 5\n    delay_seconds: 9\n    message: \
                no\n    match: {command: [b]}\n  - id: c\n    mode: confirm\n    window_seconds: \
                31\n    message: no\n    match: {command: [c]}\n";
    let found: Vec<Problem> = problems(yaml).into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        found,
        vec![
            Problem::ConfirmNeedsWindow,
            Problem::DelayNotBelowWindow {
                delay: 9,
                window: 5
            },
            Problem::ConfirmWindowTooLong { window: 31 },
        ]
    );
}

#[test]
fn test_an_allow_with_args_and_a_misfit_alignment_is_listed_twice() {
    let yaml =
        "rules:\n  - id: a\n    action: allow\n    match:\n      command: [git, status]\n      \
                align: subsequence\n      args_any: ['-x']\n";
    let found: Vec<Problem> = problems(yaml).into_iter().map(|(_, p)| p).collect();
    assert_eq!(
        found,
        vec![
            Problem::AlignmentForAction {
                align: "subsequence".to_string(),
                action: "allow".to_string()
            },
            Problem::ArgsOnAllow,
        ]
    );
}

#[test]
fn test_the_first_problem_is_the_refusal_from_document_gives() {
    let yaml = "defaults:\n  shell: fish\nrules:\n  - id: a\n    action: block\n    match: {}\n";
    let doc = document(yaml);
    let first = Config::from_document(doc.clone()).expect_err("refused");
    assert_eq!(Config::problems(&doc).first(), Some(&first));
}
