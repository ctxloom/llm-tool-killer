//! The errors' args, and the catalog: its messages and the samples, both
//! ways.

use angzarr_diagnostic::{Arg, Diagnostic};

use super::{diagnostic_samples, CliError};

fn arg_names(d: &dyn Diagnostic) -> Vec<&str> {
    d.args().into_iter().map(|(name, _)| name).collect()
}

// The refusal names the format refused, as a value (quoted as Go's
// message quotes it), never as prose.
#[test]
fn test_a_loadout_refusal_carries_the_format_refused() {
    let error = CliError::LoadoutFormat {
        format: "json".to_string(),
    };
    assert!(matches!(&error.args()[..], [("format", Arg::Str(f))] if f == "\"json\""));
}

// Each usage error carries what Go's words name, as Go writes it: the
// flag, the shorthand (`%q` of its byte) and its cluster, the command and
// the program and cobra's suggestions, the word, the value and the flag
// (`%q`), the format (`%q`).
#[test]
fn test_each_usage_error_carries_what_gos_words_name() {
    let s = |v: &str| v.to_string();
    let cases: Vec<(CliError, Vec<(&str, &str)>)> = vec![
        (
            CliError::UnknownFlag { name: s("json") },
            vec![("flag", "--json")],
        ),
        (
            CliError::UnknownShorthand {
                shorthand: b'z',
                cluster: s("zq"),
            },
            vec![("shorthand", "'z'"), ("arg", "-zq")],
        ),
        (
            CliError::UnknownShorthand {
                shorthand: 0xc3,
                cluster: s("\u{e9}"),
            },
            vec![("shorthand", "'\u{c3}'"), ("arg", "-\u{e9}")],
        ),
        (
            CliError::UnknownCommand {
                command: s("a\"b"),
                program: s("ltk"),
                suggestions: Vec::new(),
            },
            vec![("command", "\"a\\\"b\""), ("program", "\"ltk\"")],
        ),
        (
            CliError::UnknownCommand {
                command: s("v"),
                program: s("ltk"),
                suggestions: vec![s("version"), s("verify")],
            },
            vec![
                ("command", "\"v\""),
                ("program", "\"ltk\""),
                ("suggestions", "\tversion\n\tverify\n"),
            ],
        ),
        (
            CliError::NeedsArgument {
                word: s("--format"),
            },
            vec![("word", "--format")],
        ),
        (
            CliError::BadFlagSyntax { word: s("---x") },
            vec![("word", "---x")],
        ),
        (
            CliError::NotABool {
                value: s("x"),
                flag: s("-h, --help"),
            },
            vec![("value", "\"x\""), ("flag", "\"-h, --help\"")],
        ),
        (
            CliError::UnsupportedFormat { value: s("a\tb") },
            vec![("value", "\"a\\tb\"")],
        ),
        (
            CliError::LoadoutFormat { format: s("") },
            vec![("format", "\"\"")],
        ),
    ];
    for (error, expected) in cases {
        let args: Vec<(&str, String)> = error
            .args()
            .into_iter()
            .map(|(name, arg)| match arg {
                Arg::Str(value) => (name, value),
                other => panic!("{error:?}: {name} is not text: {other:?}"),
            })
            .collect();
        let expected: Vec<(&str, String)> = expected
            .into_iter()
            .map(|(n, v)| (n, v.to_string()))
            .collect();
        assert_eq!(args, expected, "{error:?}");
    }
}

// An unknown command with suggestions is a code of its own, its message
// cobra's: the question after a blank line, each suggestion on a line.
#[test]
fn test_an_unknown_command_with_suggestions_says_them_as_cobra() {
    let catalog = crate::catalog(&[]).expect("the catalog");
    let error = CliError::UnknownCommand {
        command: "verson".to_string(),
        program: "ltk".to_string(),
        suggestions: vec!["version".to_string()],
    };
    let without = CliError::UnknownCommand {
        command: "verson".to_string(),
        program: "ltk".to_string(),
        suggestions: Vec::new(),
    };
    assert_ne!(error.code(), without.code());
    assert_eq!(
        catalog.message(&error),
        "unknown command \"verson\" for \"ltk\"\n\nDid you mean this?\n\tversion\n"
    );
}

#[test]
fn test_every_error_has_a_catalog_message_with_exactly_its_args() {
    use fluent_syntax::ast::{Entry, Expression, InlineExpression, PatternElement};

    let ftl = crate::EN_US.1;
    let resource = fluent_syntax::parser::parse(ftl).expect("the catalog parses");
    let samples = diagnostic_samples();
    let mut catalog: Vec<&str> = resource
        .body
        .iter()
        .filter_map(|e| match e {
            Entry::Message(m) => Some(m.id.name),
            _ => None,
        })
        .collect();
    catalog.sort_unstable();
    let mut sampled: Vec<&str> = samples.iter().map(|s| s.code()).collect();
    sampled.sort_unstable();
    assert_eq!(catalog, sampled, "catalog messages and samples");
    for sample in samples {
        // Display is the key and args, never English.
        assert_eq!(
            sample.to_string(),
            angzarr_diagnostic::Report::of(&*sample).to_string(),
            "{}",
            sample.code()
        );
        let message = resource
            .body
            .iter()
            .find_map(|e| match e {
                Entry::Message(m) if m.id.name == sample.code() => Some(m),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no message for {}", sample.code()));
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
        // A message may say a variable twice, as Go's not-a-bool says the
        // value.
        used.sort_unstable();
        used.dedup();
        let mut args = arg_names(&*sample);
        args.sort_unstable();
        assert_eq!(used, args, "{}", sample.code());
    }
}

#[test]
fn test_each_diagnostic_renders_its_catalog_message_and_displays_as_its_key() {
    let catalog = crate::catalog(&[]).expect("the catalog loads");
    for sample in diagnostic_samples() {
        let message = catalog.render(&*sample).expect("a catalog message");
        assert!(!message.is_empty(), "{}", sample.code());
        assert!(
            sample.to_string().starts_with(sample.code()),
            "Display is the key and args, never English: {sample}"
        );
    }
}

/// The catalog is exported under the crate's package name, and every code
/// is under that name, with its message using exactly its args.
#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        angzarr_diagnostic::catalog::check(name, text, &crate::diagnostic_samples()),
        []
    );
}
