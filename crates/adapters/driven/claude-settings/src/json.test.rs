//! The reader: Go's reading of JSON, and its words for what it refuses.

use super::{parse, Json};

fn number(text: &str) -> Json {
    Json::Number(text.to_string())
}

#[test]
fn test_a_number_is_the_text_it_was_written_as() {
    for text in [
        "1234567890123456789",
        "1.50",
        "1e1000",
        "-0",
        "1E5",
        "0.1e-2",
        "-12.5E+3",
    ] {
        assert_eq!(parse(text.as_bytes()), Ok(number(text)), "{text}");
    }
}

#[test]
fn test_one_value_is_read_and_what_follows_it_is_ignored() {
    assert_eq!(parse(b"  {} x"), Ok(Json::Object(Default::default())));
    assert_eq!(parse(b"1 2"), Ok(number("1")));
    // A number ends where the grammar ends: 01 is 0 and then a 1.
    assert_eq!(parse(b"01"), Ok(number("0")));
}

#[test]
fn test_a_key_twice_is_its_last_value() {
    let doc = parse(br#"{"a": 1, "a": 2}"#).expect("JSON");
    assert_eq!(doc.get("a"), Some(&number("2")));
}

// Go decodes a lone surrogate escape, and a byte that is no UTF-8, as the
// replacement character.
#[test]
fn test_a_lone_surrogate_and_a_bad_byte_are_the_replacement_character() {
    assert_eq!(
        parse(br#""\ud800""#),
        Ok(Json::String("\u{fffd}".to_string()))
    );
    assert_eq!(
        parse(b"\"a\xffb\""),
        Ok(Json::String("a\u{fffd}b".to_string()))
    );
    // A surrogate pair is one character.
    assert_eq!(
        parse(br#""\ud83d\ude00""#),
        Ok(Json::String("\u{1f600}".to_string()))
    );
}

#[test]
fn test_escapes_are_read() {
    assert_eq!(
        parse(br#""\"\\\/\b\f\n\r\t\u00e9""#),
        Ok(Json::String("\"\\/\u{8}\u{c}\n\r\t\u{e9}".to_string()))
    );
}

// What Go says of what it cannot read.
#[test]
fn test_a_refusal_is_in_gos_words() {
    for (text, go) in [
        ("{", "unexpected EOF"),
        ("[1,", "unexpected EOF"),
        ("\"abc", "unexpected EOF"),
        (
            "{\"a\": 1,}",
            "invalid character '}' looking for beginning of object key string",
        ),
        (
            "[1,]",
            "invalid character ']' looking for beginning of value",
        ),
        ("{\"a\" 1}", "invalid character '1' after object key"),
        (
            "{\"a\": 1 \"b\"}",
            "invalid character '\"' after object key:value pair",
        ),
        ("[1 2]", "invalid character '2' after array element"),
        (
            "\u{feff}{}",
            "invalid character '\u{ef}' looking for beginning of value",
        ),
        ("nul", "unexpected EOF"),
        (
            "nulx",
            "invalid character 'x' in literal null (expecting 'l')",
        ),
        ("-x", "invalid character 'x' in numeric literal"),
        (
            "1.x",
            "invalid character 'x' after decimal point in numeric literal",
        ),
        (
            "1ex",
            "invalid character 'x' in exponent of numeric literal",
        ),
        ("\"a\nb\"", "invalid character '\\n' in string literal"),
        ("\"\\x\"", "invalid character 'x' in string escape code"),
        (
            "\"\\u12g4\"",
            "invalid character 'g' in \\u hexadecimal character escape",
        ),
        ("?", "invalid character '?' looking for beginning of value"),
    ] {
        assert_eq!(parse(text.as_bytes()), Err(go.to_string()), "{text:?}");
    }
}

// Nesting is bounded, a good deal short of Go's ten thousand.
#[test]
fn test_nesting_is_bounded() {
    let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
    assert!(parse(deep(999).as_bytes()).is_ok());
    assert_eq!(
        parse(deep(1_002).as_bytes()),
        Err("exceeded max depth".to_string())
    );
}
