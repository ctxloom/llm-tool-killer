//! The catalog: every diagnostic's message, under the crate's name, in
//! Go's words where Go has the refusal.

use command_graph::Shell;

use super::{diagnostic_samples, ParseError};

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

#[test]
fn test_each_refusal_reads_as_go_words_it() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    for (error, words) in [
        (
            ParseError::Syntax {
                shell: Shell::Bash,
                detail: "1:5: invalid parameter name".to_string(),
            },
            "1:5: invalid parameter name",
        ),
        // Go's recover boundary in Frontend.Parse.
        (
            ParseError::Internal {
                shell: Shell::Zsh,
                detail: "runtime error: index out of range".to_string(),
            },
            "internal error lowering zsh command: runtime error: index out of range",
        ),
        (
            ParseError::TooDeep {
                shell: Shell::Sh,
                limit: 7,
            },
            "sh command nested more than 7 levels deep",
        ),
        (
            ParseError::TooManyExpansions {
                shell: Shell::Mksh,
                limit: 9,
            },
            "mksh command holds more than 9 expansions",
        ),
    ] {
        assert_eq!(catalog.message(&error), words);
    }
}
