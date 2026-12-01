//! The canonical writer, on the shapes Go's encoder is particular about.

use super::canonical;

fn written(json: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(json).expect("JSON");
    String::from_utf8(canonical(&value)).expect("UTF-8")
}

#[test]
fn test_keys_are_sorted_at_every_depth_and_indented_by_two_with_a_final_newline() {
    assert_eq!(
        written(r#"{"b": [{"z": 1, "a": 2}], "a": {"y": null, "x": true}}"#),
        "{\n  \"a\": {\n    \"x\": true,\n    \"y\": null\n  },\n  \"b\": [\n    {\n      \"a\": 2,\n      \"z\": 1\n    }\n  ]\n}\n"
    );
}

#[test]
fn test_empty_containers_are_written_closed() {
    assert_eq!(written("{}"), "{}\n");
    assert_eq!(
        written(r#"{"a": {}, "b": []}"#),
        "{\n  \"a\": {},\n  \"b\": []\n}\n"
    );
}

// A number is the text it was written as, whatever float64 can hold.
#[test]
fn test_a_number_is_kept_as_written() {
    assert_eq!(
        written(r#"{"a": 1234567890123456789, "b": 1.50, "c": 1e1000, "d": -0, "e": 1E5, "f": 0.1e-2}"#),
        "{\n  \"a\": 1234567890123456789,\n  \"b\": 1.50,\n  \"c\": 1e1000,\n  \"d\": -0,\n  \"e\": 1E5,\n  \"f\": 0.1e-2\n}\n"
    );
}

// Go escapes <, > and & (and U+2028 and U+2029) so the file is safe to embed
// in HTML; ctxloom's writer does the same, so the two agree byte for byte.
#[test]
fn test_a_string_is_escaped_as_gos_encoder_escapes_it() {
    assert_eq!(
        written(r#"{"s": "<a href=\"x\">&amp;</a>", "k<>&": 1}"#),
        "{\n  \"k\\u003c\\u003e\\u0026\": 1,\n  \"s\": \"\\u003ca href=\\\"x\\\"\\u003e\\u0026amp;\\u003c/a\\u003e\"\n}\n"
    );
    assert_eq!(
        written(r#"{"s": "a\u2028b\u2029c"}"#),
        "{\n  \"s\": \"a\\u2028b\\u2029c\"\n}\n"
    );
    assert_eq!(
        written(r#"{"s": "\b\f\n\r\t\u0001\u007f\u001f\\ \/"}"#),
        "{\n  \"s\": \"\\b\\f\\n\\r\\t\\u0001\u{7f}\\u001f\\\\ /\"\n}\n"
    );
}

#[test]
fn test_text_that_is_not_ascii_is_written_as_it_is() {
    assert_eq!(
        written("{\"\u{e9}\": \"\u{e9}\u{1f600}\"}"),
        "{\n  \"\u{e9}\": \"\u{e9}\u{1f600}\"\n}\n"
    );
}
