//! The rule language's validation, rule by rule of Go's, and what each
//! field resolves to. The config reader's tests hold every one of Go's
//! verdicts on its config corpus; these pin the rules one at a time.

use command_graph::Shell;

use super::{Action, Alignment, Background, Config, Confirm, Mode};
use crate::document::Document;
use crate::{At, ConfigError, List, Problem};

/// `yaml` decoded as the config reader decodes it, then validated.
fn config(yaml: &str) -> Result<Config, ConfigError> {
    // An empty document is an empty mapping, as the config reader makes it.
    let document: Document = serde_saphyr::from_str::<Option<Document>>(yaml)
        .expect("the test's YAML decodes")
        .unwrap_or_default();
    Config::from_document(document)
}

/// One deny rule `a` with `body` (its keys, indented four), explained.
fn deny_rule(body: &str) -> String {
    format!("rules:\n  - id: a\n    message: no\n{body}")
}

/// The refusal of `yaml`: where (rule index or id, field) and what.
fn refusal(yaml: &str) -> (String, Problem) {
    match config(yaml) {
        Ok(config) => panic!("accepted: {config:?}"),
        Err(ConfigError { at, problem }) => {
            let at = match at {
                At::Rule {
                    list,
                    index,
                    id,
                    field,
                } => format!("{}[{index}] {id:?} {field}", list.key()),
                At::Defaults { field } => format!("defaults.{field}"),
            };
            (at, problem)
        }
    }
}

#[test]
fn test_an_empty_document_is_the_empty_config() {
    let empty = config("").map_err(|e| e.to_string());
    assert_eq!(empty, Ok(Config::empty()));
    let empty = Config::empty();
    assert_eq!(empty.defaults.on_parse_error, Action::Allow);
    assert_eq!(empty.defaults.shell, None);
    assert!(empty.rules.is_empty() && empty.path_rules.is_empty());
}

#[test]
fn test_each_field_resolves_to_what_it_means() {
    let config = config(
        "defaults:\n  shell: zsh\n  on_parse_error: deny\n  repeat_window_seconds: 20\n  \
         repeat_delay_seconds: 3\nrules:\n  - id: d\n    message: no\n    match:\n      \
         command: [git, push]\n      backgrounded: true\n      shells: [bash, cmd]\n  - id: \
         al\n    action: allow\n    match: {command: [git, status]}\n  - id: c\n    mode: \
         confirm\n    suggest: just push\n    match: {command: [git]}\n  - id: off\n    \
         mode: disable\n    match: {command: [git]}\npath_rules:\n  - id: p\n    message: \
         no\n    match: {path: ['*.lock', vendor/]}\n",
    )
    .expect("accepted");
    assert_eq!(config.defaults.shell, Some(Shell::Zsh));
    assert_eq!(config.defaults.on_parse_error, Action::Deny);
    let [deny, allow, confirm, off] = &config.rules[..] else {
        panic!("four rules: {:?}", config.rules)
    };
    assert_eq!(
        (deny.rule.action, deny.rule.mode, deny.matching.align),
        (Action::Deny, Mode::Enable, Alignment::Subsequence)
    );
    assert_eq!(deny.matching.backgrounded, Background::Required);
    assert_eq!(deny.matching.shells, [Shell::Bash, Shell::Cmd]);
    let sources: Vec<&str> = deny.matching.command.iter().map(|p| p.source()).collect();
    assert_eq!(sources, ["git", "push"]);
    assert_eq!(
        (
            allow.rule.action,
            allow.matching.align,
            allow.matching.backgrounded
        ),
        (Action::Allow, Alignment::Prefix, Background::Either)
    );
    assert_eq!(
        confirm.rule.mode,
        Mode::Confirm(Confirm {
            window_seconds: 20,
            delay_seconds: 3
        })
    );
    assert_eq!(confirm.rule.suggest, "just push");
    assert_eq!(off.rule.mode, Mode::Disable);
    assert_eq!(config.path_rules[0].path, ["*.lock", "vendor/"]);
}

#[test]
fn test_a_rule_needs_a_unique_id() {
    assert_eq!(
        refusal("rules:\n  - message: no\n    match: {command: [git]}\n"),
        ("rules[0] \"\" id".to_string(), Problem::MissingId)
    );
    assert_eq!(
        refusal(
            "rules:\n  - id: a\n    message: no\n    match: {command: [git]}\npath_rules:\n  \
             - id: a\n    message: no\n    match: {path: [x]}\n"
        ),
        ("path_rules[0] \"a\" id".to_string(), Problem::DuplicateId)
    );
}

#[test]
fn test_actions_modes_and_shells_are_the_languages() {
    let value = |v: &str| v.to_string();
    assert_eq!(
        refusal(&deny_rule(
            "    action: block\n    match: {command: [git]}\n"
        ))
        .1,
        Problem::InvalidAction {
            value: value("block")
        }
    );
    assert_eq!(
        refusal(&deny_rule("    mode: off\n    match: {command: [git]}\n")).1,
        Problem::InvalidMode {
            value: value("off")
        }
    );
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git], shells: [fish]}\n")),
        (
            "rules[0] \"a\" match.shells".to_string(),
            Problem::InvalidShell {
                value: value("fish")
            }
        )
    );
    assert_eq!(
        refusal("defaults:\n  shell: ksh\n"),
        (
            "defaults.shell".to_string(),
            Problem::InvalidShell {
                value: value("ksh")
            }
        )
    );
    assert_eq!(
        refusal("defaults:\n  on_parse_error: maybe\n"),
        (
            "defaults.on_parse_error".to_string(),
            Problem::InvalidAction {
                value: value("maybe")
            }
        )
    );
}

// A confirm rule needs a window, at most 30 seconds, and a delay below it;
// an oversized default every confirm rule overrides is no refusal.
#[test]
fn test_a_confirm_rule_needs_a_window_within_the_cap() {
    let confirm = |extra: &str| {
        deny_rule(&format!(
            "    mode: confirm\n{extra}    match: {{command: [git]}}\n"
        ))
    };
    assert_eq!(refusal(&confirm("")).1, Problem::ConfirmNeedsWindow);
    assert_eq!(
        refusal(&confirm("    window_seconds: 31\n")).1,
        Problem::ConfirmWindowTooLong { window: 31 }
    );
    assert!(config(&confirm("    window_seconds: 30\n")).is_ok());
    assert_eq!(
        refusal(&confirm("    window_seconds: 10\n    delay_seconds: 10\n")).1,
        Problem::DelayNotBelowWindow {
            delay: 10,
            window: 10
        }
    );
    assert!(config(&confirm("    window_seconds: 10\n    delay_seconds: 9\n")).is_ok());
    let defaults = "defaults:\n  repeat_window_seconds: 60\n";
    assert!(config(&format!(
        "{defaults}{}",
        confirm("    window_seconds: 10\n")
    ))
    .is_ok());
    assert_eq!(
        refusal(&format!("{defaults}{}", confirm(""))).1,
        Problem::ConfirmWindowTooLong { window: 60 }
    );
    // A window or a delay of 0 is the default's.
    let zero = config(&format!(
        "defaults:\n  repeat_window_seconds: 10\n  repeat_delay_seconds: 2\n{}",
        confirm("    window_seconds: 0\n    delay_seconds: 0\n")
    ))
    .expect("accepted");
    assert_eq!(
        zero.rules[0].rule.mode,
        Mode::Confirm(Confirm {
            window_seconds: 10,
            delay_seconds: 2
        })
    );
    // Only a positive per-rule window or delay overrides the default.
    let resolved = config(&format!(
        "defaults:\n  repeat_window_seconds: 10\n  repeat_delay_seconds: 2\n{}",
        confirm("    window_seconds: -5\n    delay_seconds: 0\n")
    ))
    .expect("accepted");
    assert_eq!(
        resolved.rules[0].rule.mode,
        Mode::Confirm(Confirm {
            window_seconds: 10,
            delay_seconds: 2
        })
    );
    // A window on a rule that does not confirm is ignored.
    assert!(config(&deny_rule(
        "    window_seconds: 100\n    match: {command: [git]}\n"
    ))
    .is_ok());
}

#[test]
fn test_an_enabled_deny_must_say_why() {
    let unexplained = "rules:\n  - id: a\n    match: {command: [git]}\n";
    assert_eq!(
        refusal(unexplained),
        (
            "rules[0] \"a\" message".to_string(),
            Problem::DenyUnexplained
        )
    );
    assert_eq!(
        refusal("rules:\n  - id: a\n    message: ' '\n    suggest: \"\\t\"\n    match: {command: [git]}\n").1,
        Problem::DenyUnexplained
    );
    for explained in [
        "rules:\n  - id: a\n    suggest: x\n    match: {command: [git]}\n",
        "rules:\n  - id: a\n    mode: disable\n    match: {command: [git]}\n",
        "rules:\n  - id: a\n    action: allow\n    match: {command: [git]}\n",
    ] {
        assert!(config(explained).is_ok(), "{explained}");
    }
}

#[test]
fn test_a_match_needs_a_condition() {
    for empty in ["    match: {}\n", "", "    match: {backgrounded: false}\n"] {
        assert_eq!(
            refusal(&deny_rule(empty)),
            ("rules[0] \"a\" match".to_string(), Problem::NoConditions),
            "{empty}"
        );
    }
    for only in [
        "    match: {backgrounded: true}\n",
        "    match: {shells: [cmd]}\n",
        "    match: {command: [git]}\n",
        "    match: {args_any: [x]}\n",
        "    match: {args_all: [x]}\n",
        "    match: {unless: [x]}\n",
    ] {
        assert!(config(&deny_rule(only)).is_ok(), "{only}");
    }
    assert_eq!(
        refusal("path_rules:\n  - id: p\n    message: no\n    match: {path: []}\n"),
        (
            "path_rules[0] \"p\" match.path".to_string(),
            Problem::NoConditions
        )
    );
}

// An allow is positional: no args_any or args_all, and no subsequence;
// a deny takes subsequence only; align needs a command.
#[test]
fn test_alignment_and_position_blind_args_suit_the_action() {
    let allow = |m: &str| format!("rules:\n  - id: a\n    action: allow\n    match: {m}\n");
    assert_eq!(
        refusal(&allow("{command: [git], args_any: ['-f']}")),
        (
            "rules[0] \"a\" match.args_any".to_string(),
            Problem::ArgsOnAllow
        )
    );
    assert_eq!(
        refusal(&allow("{command: [git], args_all: ['-f']}")),
        (
            "rules[0] \"a\" match.args_all".to_string(),
            Problem::ArgsOnAllow
        )
    );
    let unsuited = |align: &str, action: &str| Problem::AlignmentForAction {
        align: align.to_string(),
        action: action.to_string(),
    };
    assert_eq!(
        refusal(&allow("{command: [git], align: subsequence}")).1,
        unsuited("subsequence", "allow")
    );
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git], align: prefix}\n")).1,
        unsuited("prefix", "deny")
    );
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git], align: exact}\n")).1,
        unsuited("exact", "deny")
    );
    assert_eq!(
        refusal(&deny_rule(
            "    match: {args_any: ['-f'], align: subsequence}\n"
        )),
        (
            "rules[0] \"a\" match.align".to_string(),
            Problem::AlignmentNeedsCommand
        )
    );
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git], align: loose}\n")).1,
        Problem::InvalidAlignment {
            value: "loose".to_string()
        }
    );
    let exact = config(&allow("{command: [git, status], align: exact}")).expect("accepted");
    assert_eq!(exact.rules[0].matching.align, Alignment::Exact);
}

// Patterns: compiled field by field and named by index; an option-leading
// operand refused past the program, Go's best-effort way.
#[test]
fn test_patterns_are_compiled_and_option_checked_where_written() {
    let pattern = |v: &str| v.to_string();
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git, push, '--force']}\n")),
        (
            "rules[0] \"a\" match.command[2]".to_string(),
            Problem::OptionInCommand {
                pattern: pattern("--force")
            }
        )
    );
    for accepted in ["['-x']", "[git, '(-a|-b)']", "[cat, '-']", "[git, 'a-f']"] {
        assert!(
            config(&deny_rule(&format!("    match: {{command: {accepted}}}\n"))).is_ok(),
            "{accepted}"
        );
    }
    assert_eq!(
        refusal(&deny_rule("    match: {command: [git, '']}\n")),
        (
            "rules[0] \"a\" match.command[1]".to_string(),
            Problem::EmptyPattern
        )
    );
    let long = "a".repeat(crate::MAX_PATTERN_LEN + 1);
    assert_eq!(
        refusal(&deny_rule(&format!(
            "    match: {{command: [git, '{long}']}}\n"
        )))
        .1,
        Problem::PatternTooLong
    );
    let (at, problem) = refusal(&deny_rule(
        "    match: {command: [git], unless: ['(?=x)']}\n",
    ));
    assert_eq!(at, "rules[0] \"a\" match.unless[0]");
    assert!(
        matches!(&problem, Problem::InvalidPattern { pattern, .. } if pattern == "(?=x)"),
        "{problem:?}"
    );
    // Every field is compiled before any operand is option-checked.
    assert_eq!(
        refusal(&deny_rule(
            "    match: {command: [git, '-f'], args_any: ['(']}\n"
        ))
        .0,
        "rules[0] \"a\" match.args_any[0]"
    );
}

#[test]
fn test_path_patterns_are_globs() {
    let path =
        |p: &str| format!("path_rules:\n  - id: p\n    message: no\n    match: {{path: {p}}}\n");
    assert_eq!(
        refusal(&path("[x, '']")),
        (
            "path_rules[0] \"p\" match.path".to_string(),
            Problem::EmptyPattern
        )
    );
    assert_eq!(
        refusal(&path("['[abc']")).1,
        Problem::InvalidGlob {
            pattern: "[abc".to_string()
        }
    );
    assert!(config(&path("['@submodules', 'a//', '{a,b}']")).is_ok());
}

// Seconds are read as decimal integers with no leading zero, before any
// rule is validated, as Go's decode reads them before it validates: no
// other spelling is read otherwise than Go reads it.
#[test]
fn test_seconds_are_decimal_integers() {
    for text in ["010", "0x1e", "+10", "1_0", "10.0", "ten", "-010", ""] {
        let yaml = format!(
            "rules:\n  - id: a\n    mode: confirm\n    window_seconds: '{text}'\n    match: {{}}\n"
        );
        assert_eq!(
            refusal(&yaml),
            (
                "rules[0] \"a\" window_seconds".to_string(),
                Problem::NotAnInteger {
                    text: text.to_string()
                }
            ),
            "{text:?}"
        );
    }
    assert_eq!(
        refusal("defaults:\n  repeat_delay_seconds: 07\n").0,
        "defaults.repeat_delay_seconds"
    );
    for text in ["0", "-0", "7", "-5", "120"] {
        let yaml = format!("defaults:\n  repeat_delay_seconds: {text}\n");
        assert!(config(&yaml).is_ok(), "{text:?}");
    }
}

#[test]
fn test_a_refusal_is_located_by_id_or_by_index() {
    assert_eq!(
        refusal("rules:\n  - id: a\n    message: no\n    match: {command: [git]}\n  - message: no\n    match: {}\n"),
        ("rules[1] \"\" id".to_string(), Problem::MissingId)
    );
    let _ = List::Rules;
}

// `defaults.log_denials` is off unless written, and an empty config is off.
#[test]
fn test_log_denials_is_off_unless_the_defaults_say_so() {
    assert!(!Config::empty().defaults.log_denials);
    assert!(!config("rules: []\n").unwrap().defaults.log_denials);
    assert!(!config("defaults: {}\n").unwrap().defaults.log_denials);
    assert!(
        config("defaults:\n  log_denials: true\n")
            .unwrap()
            .defaults
            .log_denials
    );
    assert!(
        !config("defaults:\n  log_denials: false\n")
            .unwrap()
            .defaults
            .log_denials
    );
}

// What is no bool is no setting: the decode refuses it, naming the key.
#[test]
fn test_log_denials_must_be_a_bool() {
    let decoded = serde_saphyr::from_str::<Option<Document>>("defaults:\n  log_denials: [1]\n");
    assert!(decoded.is_err());
}
