//! The catalog: every diagnostic's message, under the crate's name, in
//! Go's words.

use super::{diagnostic_samples, LookupError};

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        angzarr_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

#[test]
fn test_each_refusal_is_in_gos_words() {
    let catalog = angzarr_presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let s = |v: &str| v.to_string();
    for (error, go) in [
        (
            LookupError::NoStart,
            "submodule lookup needs a start directory; got an empty path",
        ),
        (
            LookupError::NotARepository {
                path: s("/outer/sub/.git"),
            },
            "/outer/sub/.git is neither a directory nor a gitfile pointer: cannot tell where this repository ends",
        ),
        (
            LookupError::Unreadable {
                path: s("/repo/.gitmodules"),
                detail: s("permission denied"),
                cause: std::io::ErrorKind::PermissionDenied,
            },
            "read /repo/.gitmodules: permission denied",
        ),
        (
            LookupError::Unstatable {
                path: s("/repo/.git"),
                detail: s("permission denied"),
                cause: std::io::ErrorKind::PermissionDenied,
            },
            "stat /repo/.git: permission denied",
        ),
    ] {
        assert_eq!(catalog.message(&error), go);
    }
}
