//! The catalog: every diagnostic's message, under the crate's name.

use super::diagnostic_samples;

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
fn test_each_diagnostic_renders() {
    let catalog = angzarr_presentation::Catalog::en_us(&[
        crate::EN_US,
        command_rules::EN_US,
        angzarr_yaml::EN_US,
    ])
    .expect("the catalog");
    for sample in diagnostic_samples() {
        assert!(catalog.render(&*sample).is_ok(), "{}", sample.code());
    }
}
