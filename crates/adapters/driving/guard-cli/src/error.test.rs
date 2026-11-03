//! The errors' args, and the catalog: its messages and the samples, both
//! ways.

use angzarr_diagnostic::{Arg, Diagnostic};

use super::{diagnostic_samples, CliError};

fn arg_names(d: &dyn Diagnostic) -> Vec<&str> {
    d.args().into_iter().map(|(name, _)| name).collect()
}

// The refusal names the format refused, as a value, never as prose.
#[test]
fn test_a_loadout_refusal_carries_the_format_refused() {
    let error = CliError::LoadoutFormat {
        format: "json".to_string(),
    };
    assert!(matches!(&error.args()[..], [("format", Arg::Str(f))] if f == "json"));
}

// A usage error carries clap's words whole, as the text it read.
#[test]
fn test_a_usage_error_carries_claps_words() {
    let error = CliError::Usage {
        detail: "error: unexpected argument '--json' found\n".to_string(),
    };
    assert!(matches!(
        &error.args()[..],
        [("ext_err_txt", Arg::Str(d))] if d == "error: unexpected argument '--json' found\n"
    ));
}

// The usage errors Go words its own way carry what Go's words name, as
// values: the flag, the shorthand and its word, the command and the
// program, the format.
#[test]
fn test_each_usage_error_carries_what_gos_words_name() {
    let s = |v: &str| v.to_string();
    let cases: Vec<(CliError, Vec<(&str, &str)>)> = vec![
        (
            CliError::UnknownFlag { flag: s("--json") },
            vec![("flag", "--json")],
        ),
        (
            CliError::UnknownShorthand {
                shorthand: s("z"),
                arg: s("-z"),
            },
            vec![("shorthand", "z"), ("arg", "-z")],
        ),
        (
            CliError::UnknownCommand {
                command: s("bogus"),
                program: s("ltk"),
            },
            vec![("command", "bogus"), ("program", "ltk")],
        ),
        (
            CliError::NeedsArgument {
                flag: s("--format"),
            },
            vec![("flag", "--format")],
        ),
        (
            CliError::UnsupportedFormat { value: s("bogus") },
            vec![("value", "bogus")],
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
        used.sort_unstable();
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
