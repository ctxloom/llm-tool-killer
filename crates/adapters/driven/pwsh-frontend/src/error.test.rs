//! The catalog: every diagnostic's message, under the crate's name, in Go's
//! words where Go has the error.

use super::{diagnostic_samples, PwshError};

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
fn test_each_error_reads_as_go_words_it() {
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    for (error, words) in [
        (PwshError::Unavailable, "powershell executable not found"),
        (
            PwshError::TimedOut {
                deadline: "5s".to_string(),
            },
            "pwsh parse exceeded its 5s deadline and was killed",
        ),
        (
            PwshError::RunFailed {
                detail: "exit status: 7".to_string(),
                stderr: "boom".to_string(),
            },
            "pwsh parse failed: exit status: 7: boom",
        ),
        (
            PwshError::Undecodable {
                detail: "bad".to_string(),
            },
            "pwsh: decode parser output: bad",
        ),
        (
            PwshError::ParseErrors {
                detail: "Missing closing '}'".to_string(),
            },
            "pwsh: parse error: Missing closing '}'",
        ),
    ] {
        assert_eq!(catalog.message(&error), words);
    }
}
