//! Shell patterns translated as mvdan translates them, checked by what
//! they match.

use super::{compile, quote_meta, regexp, reversed, Invalid};

/// Whether `pat` matches the whole of `s`.
fn matches(pat: &str, s: &str) -> bool {
    let rx = compile(&format!("^(?:{})$", regexp(pat).expect("valid"))).expect("compiles");
    rx.is_match(s)
}

#[test]
fn test_wildcards_match_as_globs_do() {
    for (pat, s, want) in [
        ("abc", "abc", true),
        ("abc", "abd", false),
        ("a*", "abc", true),
        ("a*", "a", true),
        ("*c", "abc", true),
        ("a?c", "abc", true),
        ("a?c", "ac", false),
        ("a.c", "abc", false),
        ("a.c", "a.c", true),
        ("a+", "aa", false),
        ("a+", "a+", true),
        ("(a|b)", "a", false),
        ("(a|b)", "(a|b)", true),
        ("a{1}", "a{1}", true),
        ("^a$", "^a$", true),
        ("*", "a\nb", true),
        ("?", "\u{e9}", true),
        ("a\\*", "a*", true),
        ("a\\*", "ab", false),
        ("\\a", "a", true),
    ] {
        assert_eq!(matches(pat, s), want, "{pat:?} {s:?}");
    }
}

#[test]
fn test_brackets_match_as_globs_do() {
    for (pat, s, want) in [
        ("[ab]", "a", true),
        ("[ab]", "c", false),
        ("[!ab]", "c", true),
        ("[!ab]", "a", false),
        ("[^ab]", "c", true),
        ("[a-c]", "b", true),
        ("[a-c]", "d", false),
        ("[]a]", "]", true),
        ("[!]a]", "]", false),
        ("[[:digit:]]", "5", true),
        ("[[:digit:]]", "x", false),
        ("[[:alpha:][:digit:]]", "x", true),
        ("[a\\]]", "]", true),
        ("[a\\-z]", "-", true),
        ("[a\\-z]", "m", false),
        ("[&]", "&", true),
        ("[~]", "~", true),
        ("[a^]", "^", true),
        ("[[]", "[", true),
        ("[x", "[x", true),
        ("a[", "a[", true),
        ("[", "[", true),
        ("[!", "[!", true),
        ("[]", "[]", true),
        ("[a-]", "-", true),
    ] {
        assert_eq!(matches(pat, s), want, "{pat:?} {s:?}");
    }
}

#[test]
fn test_invalid_patterns_are_refused() {
    for pat in [
        "a\\",
        "[z-a]",
        "[[:nope:]]",
        "[[.a.]]",
        "[[=a=]]",
        "[[:alpha]",
    ] {
        assert_eq!(regexp(pat), Err(Invalid), "{pat:?}");
    }
    // An unmatched bracket with a bad class is still refused, as in Go.
    assert_eq!(regexp("[[:nope:]"), Err(Invalid));
    // An unmatched one is a literal: the rest reparsed.
    assert_eq!(regexp("[z-a"), Ok("(?s)\\[z\\-a".to_string()));
}

#[test]
fn test_a_reversed_pattern_matches_the_reversed_text() {
    for (pat, s) in [
        ("ab*", "abxyz"),
        ("*.go", "main.go"),
        ("[ab]?c", "acc"),
        ("x\\*", "x*"),
    ] {
        let forward = compile(&format!("^(?:{})$", regexp(pat).expect("valid"))).expect("compiles");
        let backward =
            compile(&format!("^(?:{})$", reversed(pat).expect("valid"))).expect("compiles");
        let back: String = s.chars().rev().collect();
        assert!(forward.is_match(s) && backward.is_match(&back), "{pat:?}");
    }
}

#[test]
fn test_quote_meta_escapes_the_pattern_characters() {
    assert_eq!(quote_meta("a*b?c[d\\e]f"), "a\\*b\\?c\\[d\\\\e]f");
    assert_eq!(quote_meta("plain"), "plain");
}
