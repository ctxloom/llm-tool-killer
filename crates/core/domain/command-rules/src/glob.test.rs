//! doublestar's ValidatePattern, case by case.

use super::valid_glob;

#[test]
fn test_a_glob_is_valid_as_doublestar_validates_it() {
    for (pattern, valid) in [
        ("*.lock", true),
        ("src/**/*.go", true),
        ("{a,b}.txt", true),
        ("{a,{b,c}}", true),
        ("[!x]y", true),
        ("[^x]y", true),
        ("[]]", false),
        ("[]", false),
        ("[!]", false),
        ("[^]", false),
        ("[", false),
        ("[abc", false),
        ("[a\\]]", true),
        ("[a\\", false),
        ("a{b", false),
        ("a}", false),
        ("a\\", false),
        ("a\\*b", true),
        ("", true),
        ("vendor", true),
    ] {
        assert_eq!(valid_glob(pattern), valid, "{pattern:?}");
    }
}
