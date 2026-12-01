//! The catalog: every diagnostic's message, under the crate's name.

use super::diagnostic_samples;

/// What the catalog check says of the catalog, but for each `<code>-fix`
/// id: the check knows ids by sample, and a fix is no code of its own. A fix
/// is held here to what it is: rendered, with its code's args, as the fix
/// of some sample.
#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    let samples = diagnostic_samples();
    let catalog =
        presentation::Catalog::en_us(&[crate::EN_US, command_rules::EN_US]).expect("the catalog");
    let mut fixed: Vec<String> = samples
        .iter()
        .filter(|sample| catalog.fix(&***sample).is_some())
        .map(|sample| format!("{}-fix", sample.code()))
        .collect();
    fixed.sort();
    fixed.dedup();
    let unsampled: Vec<String> = coded_diagnostic::catalog::check(name, text, &samples)
        .into_iter()
        .map(|problem| match problem {
            coded_diagnostic::catalog::Problem::Unsampled { id } if id.ends_with("-fix") => id,
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(unsampled, fixed);
}

#[test]
fn test_each_diagnostic_renders() {
    let catalog =
        presentation::Catalog::en_us(&[crate::EN_US, command_rules::EN_US]).expect("the catalog");
    for sample in diagnostic_samples() {
        assert!(catalog.render(&*sample).is_ok(), "{}", sample.code());
    }
}
