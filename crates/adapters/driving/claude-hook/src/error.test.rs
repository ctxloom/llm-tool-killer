//! The catalog: every diagnostic's message, under the crate's name.

use super::{diagnostic_samples, Undecodable};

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
fn test_an_undecodable_payload_says_the_decoders_account() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    assert_eq!(
        catalog.message(&Undecodable {
            detail: "unexpected end of JSON input".to_string()
        }),
        "unexpected end of JSON input"
    );
}
