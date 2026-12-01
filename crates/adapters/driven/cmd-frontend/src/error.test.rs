//! The catalog: every diagnostic's message, under the crate's name, in Go's
//! words.

use super::{diagnostic_samples, UnexpectedToken};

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
fn test_an_unmatched_paren_reads_as_go_words_it() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    assert_eq!(
        catalog.message(&UnexpectedToken {
            token: ")".to_string()
        }),
        "unexpected \")\" at top level (unmatched ')' or similar)"
    );
}
