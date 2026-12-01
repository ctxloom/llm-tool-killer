//! Brace expansion as mvdan's, checked over literal words.

use super::{expand, LIMIT};
use crate::syntax::Part;

/// The words `text` (one unquoted literal) expands to.
fn words(text: &str) -> Option<Vec<String>> {
    let word = vec![Part::Lit(text.to_string())];
    expand(&word).expect("expands").map(|ws| {
        ws.into_iter()
            .map(|w| {
                w.into_iter()
                    .map(|p| match p {
                        Part::Lit(s) => s,
                        other => panic!("{other:?}"),
                    })
                    .collect()
            })
            .collect()
    })
}

fn w(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|s| s.to_string()).collect())
}

#[test]
fn test_lists_and_sequences_expand() {
    assert_eq!(words("plain"), None);
    assert_eq!(words("a{b,c}d"), w(&["abd", "acd"]));
    assert_eq!(words("{a,b}{1,2}"), w(&["a1", "a2", "b1", "b2"]));
    assert_eq!(words("{a,{b,c}}"), w(&["a", "b", "c"]));
    assert_eq!(words("{1..3}"), w(&["1", "2", "3"]));
    assert_eq!(words("{3..1}"), w(&["3", "2", "1"]));
    assert_eq!(words("{1..7..3}"), w(&["1", "4", "7"]));
    assert_eq!(words("{7..1..-3}"), w(&["7", "4", "1"]));
    assert_eq!(words("{1..3..0}"), w(&["1", "2", "3"]));
    assert_eq!(words("{a..c}"), w(&["a", "b", "c"]));
    assert_eq!(words("{c..a}"), w(&["c", "b", "a"]));
    assert_eq!(words("{01..03}"), w(&["01", "02", "03"]));
    assert_eq!(words("{-1..1}"), w(&["-1", "0", "1"]));
    assert_eq!(words("{-01..1}"), w(&["-01", "000", "001"]));
    assert_eq!(words("x{,y}"), w(&["x", "xy"]));
}

/// What is no expansion stays the text it is.
#[test]
fn test_what_is_no_expansion_stays_as_written() {
    for text in [
        "{a}",
        "{a",
        "a}",
        "{a,b",
        "a,b}",
        "{}",
        "{1..}",
        "{1..a}",
        "{a..1}",
        "{aa..b}",
        "{1..2..x}",
        "{1..2..3..4}",
        "\\{a,b}",
        "{a\\,b}",
        "a.b",
        "{a.b}",
    ] {
        // A word with no `{` is not looked at (mvdan's SplitBraces).
        let want = if text.contains('{') { w(&[text]) } else { None };
        assert_eq!(words(text), want, "{text:?}");
    }
    // A comma makes a sequence a list, its dots literal; dots after a
    // comma are literal.
    assert_eq!(words("{1..2,3}"), w(&["1..2", "3"]));
    assert_eq!(words("{1,2..3}"), w(&["1", "2..3"]));
}

/// More than mvdan's 16Ki words, or braces nested past the limit, is an
/// error: the word takes the literal fallback.
#[test]
fn test_limits() {
    let at = vec![Part::Lit("{1..16384}".to_string())];
    assert_eq!(
        expand(&at).expect("at the limit").map(|w| w.len()),
        Some(LIMIT)
    );
    for over in [
        "{1..16385}".to_string(),
        "{a,b}".repeat(15),
        format!(
            "{}x{}",
            "{a,".repeat(crate::NESTING_LIMIT + 1),
            "}".repeat(crate::NESTING_LIMIT + 1)
        ),
        format!("{}{}", "x".repeat(crate::VALUE_LIMIT), "{a,b}"),
    ] {
        assert!(
            expand(&vec![Part::Lit(over.clone())]).is_err(),
            "{}",
            &over[..over.len().min(40)]
        );
    }
}

/// Parts that are not literal travel with the words they are in.
#[test]
fn test_other_parts_travel_with_their_word() {
    let word = vec![
        Part::Lit("{".into()),
        Part::Sgl {
            text: "x".into(),
            dollar: false,
        },
        Part::Lit(",y}z".into()),
    ];
    let out = expand(&word).expect("expands").expect("braces");
    assert_eq!(out.len(), 2);
    assert!(matches!(&out[0][..], [Part::Sgl { .. }, Part::Lit(z)] if z == "z"));
    assert!(matches!(&out[1][..], [Part::Lit(y), Part::Lit(z)] if y == "y" && z == "z"));
}
