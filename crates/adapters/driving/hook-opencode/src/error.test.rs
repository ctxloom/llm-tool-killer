//! The catalog: every diagnostic's message, under the crate's name.

use super::{diagnostic_samples, Unreadable};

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
fn test_each_refusal_says_what_the_payload_was() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    for (error, said) in [
        (
            Unreadable::NotJson {
                ext_err_txt: "unexpected EOF".to_string(),
            },
            "the hook payload is not JSON: unexpected EOF",
        ),
        (Unreadable::NotAnObject, "the hook payload is not a JSON object"),
        (Unreadable::NoTool, "the hook payload names no tool"),
        (
            Unreadable::NotBeforeATool {
                event: "tool.after".to_string(),
            },
            "the hook payload is for tool.after, and ltk gates a call before the tool runs (tool.before)",
        ),
    ] {
        assert_eq!(catalog.message(&error), said);
    }
}
