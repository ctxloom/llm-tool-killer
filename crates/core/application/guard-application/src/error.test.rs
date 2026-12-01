//! The catalog: every diagnostic's message, with its fix.

use super::diagnostic_samples;

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    let samples = diagnostic_samples();
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    let mut fixed: Vec<String> = samples
        .iter()
        .filter(|sample| catalog.fix(&***sample).is_some())
        .map(|sample| format!("{}-fix", sample.code()))
        .collect();
    fixed.sort();
    let unsampled: Vec<String> = coded_diagnostic::catalog::check(name, text, &samples)
        .into_iter()
        .map(|problem| match problem {
            coded_diagnostic::catalog::Problem::Unsampled { id } if id.ends_with("-fix") => id,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(unsampled, fixed);
}
