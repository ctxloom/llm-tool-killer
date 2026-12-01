//! The catalog: every diagnostic's message, with exactly its args, under
//! the crate's name.

use super::diagnostic_samples;

#[test]
fn test_every_diagnostic_has_a_catalog_message_with_exactly_its_args() {
    use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement};

    let resource = fluent_syntax::parser::parse(crate::EN_US.1).expect("the catalog parses");
    let samples = diagnostic_samples();
    let all: Vec<&str> = resource
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => Some(m.id.name),
            _ => None,
        })
        .collect();
    // A `<code>-fix` message is the remedy of a code, no code of its own.
    let (fixes, mut catalog): (Vec<&str>, Vec<&str>) =
        all.into_iter().partition(|id| id.ends_with("-fix"));
    catalog.sort_unstable();
    for fix in fixes {
        let code = fix.trim_end_matches("-fix");
        assert!(catalog.contains(&code), "{fix} has a code to mend");
    }
    let mut sampled: Vec<&str> = samples.iter().map(|s| s.code()).collect();
    sampled.sort_unstable();
    sampled.dedup();
    assert_eq!(catalog, sampled, "catalog messages and samples");
    for sample in &samples {
        assert_eq!(
            sample.to_string(),
            coded_diagnostic::Report::of(&**sample).to_string()
        );
        let message = resource
            .body
            .iter()
            .find_map(|e| match e {
                Entry::Message(m) if m.id.name == sample.code() => Some(m),
                _ => None,
            })
            .expect("a message");
        let mut used: Vec<&str> = message
            .value
            .iter()
            .flat_map(|p| &p.elements)
            .filter_map(|el| match el {
                PatternElement::Placeable {
                    expression: Expression::Inline(InlineExpression::VariableReference { id }),
                } => Some(id.name),
                _ => None,
            })
            .collect();
        used.sort_unstable();
        let mut args: Vec<&str> = sample.args().into_iter().map(|(n, _)| n).collect();
        args.sort_unstable();
        assert_eq!(used, args, "{}", sample.code());
    }
}

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    // The check knows ids by sample, and a `<code>-fix` is no code of its
    // own: each is held to what it is, rendered as the fix of some sample.
    let samples = diagnostic_samples();
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let mut fixed: Vec<String> = samples
        .iter()
        .filter(|sample| catalog.fix(&***sample).is_some())
        .map(|sample| format!("{}-fix", sample.code()))
        .collect();
    fixed.sort();
    fixed.dedup();
    let unsampled: Vec<String> = coded_diagnostic::catalog::check(name, text, &samples)
        .into_iter()
        .map(|problem| match problem {
            coded_diagnostic::catalog::Problem::Unsampled { id } if id.ends_with("-fix") => id,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(unsampled, fixed);
}

// Go's own words: one refusal of each location, rendered.
#[test]
fn test_a_refusal_renders_as_gos_rule_error() {
    use crate::{At, ConfigError, List, Problem};

    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let at = |id: &str, field: &str| At::Rule {
        list: List::Rules,
        index: 2,
        id: id.to_string(),
        field: field.to_string(),
    };
    for (error, go) in [
        (
            ConfigError {
                at: at("a", "action"),
                problem: Problem::InvalidAction {
                    value: "block".to_string(),
                },
            },
            "rule \"a\": action: invalid action (want allow or deny): \"block\"",
        ),
        (
            ConfigError {
                at: at("", "id"),
                problem: Problem::MissingId,
            },
            "rules[2]: id: missing id",
        ),
        (
            ConfigError {
                at: At::Defaults { field: "shell" },
                problem: Problem::InvalidShell {
                    value: "fish".to_string(),
                },
            },
            "defaults.shell: unknown shell \"fish\"",
        ),
        (
            ConfigError {
                at: at("a", "mode"),
                problem: Problem::DelayNotBelowWindow {
                    delay: 12,
                    window: 10,
                },
            },
            "rule \"a\": mode: delay_seconds must be less than the confirm window: 12 >= 10",
        ),
    ] {
        assert_eq!(catalog.message(&error), go);
    }
}

// A removed form is found under `match`, at the key it was written as.
#[test]
fn test_each_removed_form_has_its_key() {
    use crate::Removed;

    let keys: Vec<&str> = [
        Removed::UnlessArgContains,
        Removed::MinOperands,
        Removed::MatchPath,
        Removed::ScalarCommand,
    ]
    .into_iter()
    .map(Removed::key)
    .collect();
    assert_eq!(
        keys,
        ["unless_arg_contains", "min_operands", "path", "command"]
    );
}
