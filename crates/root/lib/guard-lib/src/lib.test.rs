//! The shipped rules files, and the count of a file's rules.

use guard_ports::RuleCounter;

use super::{RulesInText, DEFAULT_RULES, EMPTY_RULES, STARTERS};

// The defaults gate something: they parse, and hold rules of both kinds Go
// ltk 0.7 ships.
#[test]
fn test_the_shipped_defaults_parse_and_hold_rules() {
    let count = RulesInText
        .count(DEFAULT_RULES)
        .expect("the defaults parse");
    assert!(count >= 17, "{count}");
    assert_eq!(STARTERS.defaults, DEFAULT_RULES);
}

#[test]
fn test_the_empty_starter_is_a_valid_config_with_no_rules() {
    assert_eq!(RulesInText.count(EMPTY_RULES), Ok(0));
    assert_eq!(STARTERS.empty, EMPTY_RULES);
}

// An empty or comment-only document is a valid, rule-less one, as the rule
// language reads it; text that is no rules file is an error.
#[test]
fn test_a_document_that_is_no_rules_file_is_an_error() {
    assert_eq!(RulesInText.count(""), Ok(0));
    assert_eq!(RulesInText.count("# only\n"), Ok(0));
    assert!(RulesInText.count("rules: 3\n").is_err());
    assert!(RulesInText.count("bogus: 1\n").is_err());
    assert!(RulesInText
        .count("rules:\n  - id: a\n    match: {command: [git]}\n")
        .is_err());
}

#[test]
fn test_rules_and_file_rules_are_counted_together() {
    let text = "rules:\n  - id: a\n    message: no\n    match: {command: [git]}\npath_rules:\n  - id: p\n    message: no\n    match: {path: [x]}\n";
    assert_eq!(RulesInText.count(text), Ok(2));
}
