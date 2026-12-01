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
fn test_the_extensions_version_key_is_a_generation_0_file_that_migrates() {
    let inspected = inspect("version: 1\nrules: []\n");
    assert_eq!(said(&inspected), vec![]);
    assert!(inspected.config.is_some());
    let generation = inspected.generation.expect("a generation");
    assert_eq!(
        (generation.found, generation.current, generation.migrated()),
        (0, 2, true)
    );
    assert_eq!(inspected.schema_version, None);
}

#[test]
fn test_a_current_generation_file_is_not_migrated() {
    let inspected = inspect("schema_version: 2\nrules: []\n");
    let generation = inspected.generation.expect("a generation");
    assert_eq!((generation.found, generation.migrated()), (2, false));
    assert_eq!(inspected.schema_version, Some(2));
}

#[test]
fn test_the_old_shapes_load_as_their_current_form_with_their_rules_placed() {
    // A scalar command, a scalar path in a path rule, min_operands, and a
    // command rule that only names a path (which becomes a path rule).
    let yaml = "rules:\n  - id: a\n    message: no\n    match:\n      command: git push\n  - id: \
                b\n    message: no\n    match:\n      path: '*.rs'\n  - id: c\n    message: \
                no\n    match:\n      command: [git]\n      min_operands: 2\npath_rules:\n  - id: \
                p\n    message: no\n    match:\n      path: vendor/\n";
    let inspected = inspect(yaml);
    assert_eq!(said(&inspected), vec![]);
    let config = inspected.config.expect("loads");
    assert_eq!(
        config
            .rules
            .iter()
            .map(|r| r.rule.id.as_str())
            .collect::<Vec<_>>(),
        ["a", "c"]
    );
    assert_eq!(
        config
            .path_rules
            .iter()
            .map(|r| r.rule.id.as_str())
            .collect::<Vec<_>>(),
        ["p", "b"]
    );
    assert_eq!(config.rules[0].matching.command[1].source(), "push");
    assert_eq!(config.rules[1].matching.command.len(), 3);
    assert_eq!(
        inspected.spans.rules,
        vec![
            Span {
                start_line: 2,
                end_line: 5
            },
            Span {
                start_line: 10,
                end_line: 14
            }
        ]
    );
    assert_eq!(
        inspected.spans.path_rules,
        vec![
            Span {
                start_line: 16,
                end_line: 19
            },
            Span {
                start_line: 6,
                end_line: 9
            }
        ]
    );
}

#[test]
fn test_a_problem_in_a_migrated_rule_is_placed_where_the_file_has_it() {
    // `b` becomes the file's only path rule; its glob is invalid.
    let yaml = "rules:\n  - id: a\n    message: no\n    match: {command: [git]}\n  - id: b\n    \
                message: no\n    match:\n      path: '[a'\n";
    let found = said(&inspect(yaml));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "command-rules-invalid-glob");
    assert_eq!(
        (found[0].1.as_deref(), found[0].2.as_str()),
        (Some("b"), "rules[1].match.path")
    );
    assert_eq!(found[0].3, 8);
}

#[test]
fn test_what_no_step_can_say_is_refused_with_its_removed_form() {
    let yaml =
        "rules:\n  - id: a\n    message: no\n    match:\n      command: [git]\n      align: \
                exact\n      min_operands: 2\n";
    let found = said(&inspect(yaml));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "command-rules-removed-min-operands");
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
    let yaml = "schema_version: 2\nrules:\n  - id: a\n    message: no\n    match:\n      command: git push\n";
    assert_eq!(
        said(&inspect(yaml)),
        vec![(
            s("command-rules-removed-scalar-command"),
            Some(s("a")),
            s("rules[0].match.command"),
            6,
            7
        )]
    );
}

#[test]
fn test_every_removed_form_is_listed_not_only_the_first() {
    let yaml = "schema_version: 2\nrules:\n  - id: a\n    message: no\n    match:\n      command: [git]\n      \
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
    let yaml = "schema_version: 2\npath_rules:\n  - id: p\n    message: no\n    match:\n      path: '*.rs'\n";
    let found = said(&inspect(yaml));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "rules-config-decode");
    assert_eq!(found[0].1.as_deref(), Some("p"));
    assert_eq!(found[0].2, "path_rules[0].match.path");
    assert_eq!(found[0].3, 6);
}

#[test]
fn test_the_stamp_is_judged_at_its_line() {
    assert_eq!(
        said(&inspect("rules: []\nschema_version: 3\n")),
        vec![(s("rules-config-too-new"), None, s("schema_version"), 2, 17)]
    );
    // Generation 0 is read: it is what an unstamped file is.
    assert_eq!(said(&inspect("schema_version: 0\n")), vec![]);
    assert_eq!(
        said(&inspect("schema_version: -1\n")),
        vec![(
            s("rules-config-version-not-an-integer"),
            None,
            s("schema_version"),
            1,
            17
        )]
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
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/configs");
    let fs = file_system::Os::new(os::host(), &dir).expect("the fixtures dir");
    for (name, text) in cases {
        let read = crate::load(&fs, Path::new(&name)).map(|loaded| loaded.config().clone());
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

/// An edit as line, column, end line, end column and text.
type Edited = (u32, u32, u32, u32, String);

/// The edits of the problems of `yaml`, with each problem's code, in order.
fn edits(yaml: &str) -> Vec<(String, Option<Edited>)> {
    inspect(yaml)
        .problems
        .into_iter()
        .map(|p| {
            (
                p.diagnostic.code().to_string(),
                p.edit
                    .map(|e| (e.line, e.column, e.end_line, e.end_column, e.text)),
            )
        })
        .collect()
}

#[test]
fn test_a_misspelt_key_is_mended_by_renaming_it() {
    let found = edits("path_rule:\n  - id: a\n");
    assert_eq!(
        found,
        vec![(
            s("rules-config-unknown-key"),
            Some((1, 1, 1, 10, s("path_rules")))
        )]
    );
}

#[test]
fn test_a_key_that_is_nothing_like_one_that_belongs_has_no_edit() {
    let found =
        edits("rules:\n  - id: a\n    colour: red\n    message: no\n    match: {command: [ls]}\n");
    assert_eq!(found, vec![(s("rules-config-unknown-key"), None)]);
}

#[test]
fn test_a_scalar_command_in_a_current_file_is_mended_by_the_list_it_means() {
    let yaml = "schema_version: 2\nrules:\n  - id: a\n    message: no\n    match:\n      command: git push\n";
    assert_eq!(
        edits(yaml),
        vec![(
            s("command-rules-removed-scalar-command"),
            Some((6, 16, 6, 24, s("[git, push]")))
        )]
    );
}

#[test]
fn test_a_word_that_is_a_pattern_is_escaped_and_quoted_in_the_list() {
    let yaml = "schema_version: 2\nrules:\n  - id: a\n    message: no\n    match:\n      command: go test ./...\n";
    let found = edits(yaml);
    assert_eq!(
        found[0].1.as_ref().expect("an edit").4,
        r"[go, test, '\./\.\.\.']"
    );
}

#[test]
fn test_a_word_in_the_wrong_case_is_mended_by_lowering_it() {
    let yaml = "rules:\n  - id: a\n    action: Deny\n    message: no\n    match: {command: [ls]}\n";
    assert_eq!(
        edits(yaml),
        vec![(
            s("command-rules-invalid-action"),
            Some((3, 13, 3, 17, s("deny")))
        )]
    );
}

#[test]
fn test_seconds_with_a_leading_zero_are_mended_by_writing_them_in_decimal() {
    let yaml = "rules:\n  - id: a\n    mode: confirm\n    window_seconds: 010\n    message: no\n    match: {command: [ls]}\n";
    assert_eq!(
        edits(yaml),
        vec![
            (s("command-rules-confirm-needs-window"), None),
            (
                s("command-rules-not-an-integer"),
                Some((4, 21, 4, 24, s("10")))
            )
        ]
    );
}

#[test]
fn test_a_fix_that_is_a_choice_or_a_thing_to_write_has_no_edit() {
    // An unexplained deny, a duplicate id, an invalid action that is no
    // case's difference.
    let yaml = "rules:\n  - id: a\n    match: {command: [ls]}\n  - id: a\n    action: block\n    message: no\n    match: {command: [ls]}\n";
    for (code, edit) in edits(yaml) {
        assert_eq!(edit, None, "{code}");
    }
}

/// The columns are 1-based UTF-16 code units, as an LSP position counts
/// them: a character outside the BMP is two.
#[test]
fn test_columns_count_utf16_code_units_after_a_non_bmp_character() {
    let line = "  - {id: \"\u{1F600}\", action: Deny, message: no, match: {command: [ls]}}";
    let yaml = format!("rules:\n{line}\n");
    let prefix = &line[..line.find("Deny").expect("the value")];
    let (chars, units) = (
        prefix.chars().count() as u32,
        prefix.encode_utf16().count() as u32,
    );
    assert_eq!(units, chars + 1, "the emoji is two units and one character");
    let inspected = inspect(&yaml);
    let problem = &inspected.problems[0];
    assert_eq!(problem.diagnostic.code(), "command-rules-invalid-action");
    assert_eq!((problem.line, problem.column), (2, units + 1));
    let edit = problem.edit.as_ref().expect("a case mend");
    assert_eq!((edit.line, edit.column), (2, units + 1));
    assert_eq!((edit.end_line, edit.end_column), (2, units + 5));
}

#[test]
fn test_a_key_after_a_non_bmp_character_is_placed_in_utf16_units_too() {
    let line = "{rules: [\"\u{1F600}\"], path_rule: []}";
    let yaml = format!("{line}\n");
    let prefix = &line[..line.find("path_rule").expect("the key")];
    let units = prefix.encode_utf16().count() as u32 + 1;
    assert_eq!(units, prefix.chars().count() as u32 + 2);
    let inspected = inspect(&yaml);
    let problem = inspected
        .problems
        .iter()
        .find(|p| p.diagnostic.code() == "rules-config-unknown-key")
        .expect("an unknown key");
    assert_eq!((problem.line, problem.column), (1, units));
    let edit = problem.edit.as_ref().expect("a typo mend");
    assert_eq!((edit.column, edit.end_column), (units, units + 9));
}
