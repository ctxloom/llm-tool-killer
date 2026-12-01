//! The catalog: every diagnostic's message, under the crate's name, in
//! Go's words.

use super::{diagnostic_samples, EngineError};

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
fn test_each_refusal_is_in_gos_words() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let s = |v: &str| v.to_string();
    for (error, go) in [
        (
            EngineError::Parse {
                ext_err_txt: s("unexpected EOF"),
            },
            "parse existing settings: unexpected EOF",
        ),
        (
            EngineError::NotAnObject { key: s("hooks") },
            "settings field \"hooks\" is not an object",
        ),
        (
            EngineError::NotAnArray {
                key: s("PreToolUse"),
            },
            "settings field \"PreToolUse\" is not an array",
        ),
        (
            EngineError::NoHome {
                ext_err_txt: s("$HOME is not defined"),
            },
            "$HOME is not defined",
        ),
    ] {
        assert_eq!(catalog.message(&error), go);
    }
}
