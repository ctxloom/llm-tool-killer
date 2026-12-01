//! The catalog: every diagnostic's message, under the crate's name, in Go's
//! words where Go has the error.

use super::{diagnostic_samples, Trouble};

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
fn test_each_trouble_reads_as_go_words_it() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let at = |detail: &str| ("/p/.ltk/state.json".to_string(), detail.to_string());
    let (path, detail) = at("boom");
    assert_eq!(
        catalog.message(&Trouble::Unreadable { path, detail }),
        "read /p/.ltk/state.json: boom"
    );
    let (path, detail) = at("unexpected end of JSON input");
    assert_eq!(
        catalog.message(&Trouble::Corrupt { path, detail }),
        "decode /p/.ltk/state.json: unexpected end of JSON input (every live override was discarded)"
    );
    let (path, detail) = at("denied");
    assert_eq!(
        catalog.message(&Trouble::Unwritable { path, detail }),
        "write /p/.ltk/state.json: denied"
    );
}
