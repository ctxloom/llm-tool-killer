//! Go's quoting and encoders, held to what Go writes (`strconv`,
//! encoding/json, yaml.v3 and go-toml v2 as Go ltk 0.7 links them; the
//! recorded surface covers them end to end).

use super::{json_string, quote, quote_byte, quote_words, to_lower, toml_string, yaml_message};

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

#[test]
fn test_quote_is_gos_percent_q() {
    for (s, quoted) in [
        ("bogus", r#""bogus""#),
        ("", r#""""#),
        ("a\"b", r#""a\"b""#),
        ("a\\b", r#""a\\b""#),
        ("\u{7}\u{8}\u{c}\n\r\t\u{b}", r#""\a\b\f\n\r\t\v""#),
        ("\u{1}\u{1f}\u{7f}", r#""\x01\x1f\x7f""#),
        ("\u{e9}", "\"\u{e9}\""),
        ("\u{1f600}", "\"\u{1f600}\""),
        ("\u{a0}", r#""\u00a0""#),
        ("\u{2028}", r#""\u2028""#),
        ("\u{ad}", r#""\u00ad""#),
        ("\u{feff}", r#""\ufeff""#),
        ("\u{e000}", r#""\ue000""#),
        ("\u{f0000}", r#""\U000f0000""#),
        ("\u{85}", r#""\u0085""#),
        ("a b", r#""a b""#),
        ("'", r#""'""#),
        ("~", r#""~""#),
        ("\u{fdd0}", r#""\ufdd0""#),
        ("\u{fffe}", r#""\ufffe""#),
        ("\u{1ffff}", r#""\U0001ffff""#),
        ("\u{fe}", "\"\u{fe}\""),
        ("\u{10000}", "\"\u{10000}\""),
    ] {
        assert_eq!(quote(s), quoted, "{s:?}");
    }
}

#[test]
fn test_a_byte_is_quoted_as_the_character_of_its_code_point() {
    for (b, quoted) in [
        (b'z', "'z'"),
        (b'\'', r"'\''"),
        (b'\\', r"'\\'"),
        (b'"', "'\"'"),
        (0xc3, "'\u{c3}'"),
        (0x01, r"'\x01'"),
        (b'\t', r"'\t'"),
        (0x85, r"'\u0085'"),
        (0xa0, r"'\u00a0'"),
    ] {
        assert_eq!(quote_byte(b), quoted, "{b:#x}");
    }
}

#[test]
fn test_words_are_backquoted_where_go_can() {
    assert_eq!(quote_words(&words(&["bogus"])), "[`bogus`]");
    assert_eq!(quote_words(&words(&["bogus", "x"])), "[`bogus` `x`]");
    assert_eq!(quote_words(&words(&["a`b"])), r#"["a`b"]"#);
    assert_eq!(quote_words(&words(&["a\tb"])), "[`a\tb`]");
    assert_eq!(quote_words(&words(&["a\nb"])), r#"["a\nb"]"#);
    assert_eq!(quote_words(&words(&["\u{7f}"])), r#"["\x7f"]"#);
    assert_eq!(quote_words(&words(&["\u{feff}"])), r#"["\ufeff"]"#);
    assert_eq!(quote_words(&words(&["\u{e9}"])), "[`\u{e9}`]");
    assert_eq!(quote_words(&[]), "[]");
}

#[test]
fn test_a_json_string_is_encoding_jsons() {
    for (s, encoded) in [
        ("unknown flag: --bogus", r#""unknown flag: --bogus""#),
        ("<&>", r#""\u003c\u0026\u003e""#),
        ("a\"b\\c", r#""a\"b\\c""#),
        ("\n\r\t\u{8}\u{c}", r#""\n\r\t\b\f""#),
        ("\u{1}\u{1f}", r#""\u0001\u001f""#),
        ("\u{7f}", "\"\u{7f}\""),
        ("\u{2028}\u{2029}", r#""\u2028\u2029""#),
        ("\u{e9}\u{1f600}", "\"\u{e9}\u{1f600}\""),
    ] {
        assert_eq!(json_string(s), encoded, "{s:?}");
    }
}

#[test]
fn test_a_yaml_message_is_yaml_v3s() {
    for (s, encoded) in [
        ("plain", "plain"),
        ("unknown flag: --bogus", "'unknown flag: --bogus'"),
        ("it's: odd", "'it''s: odd'"),
        ("a\tb: c", "\"a\\tb: c\""),
        ("a: \u{1}", "\"a: \\x01\""),
        ("a: \r", "\"a: \\r\""),
        ("a: \u{85}", "\"a: \\N\""),
        ("a: \u{a0}", "'a: \u{a0}'"),
        ("a: \u{1f600}", "\"a: \\U0001F600\""),
        ("a: \u{feff}", "\"a: \\uFEFF\""),
        ("a: \u{7f}", "\"a: \\x7F\""),
        ("a: \"\\", "'a: \"\\'"),
        ("a: -\u{2028}b", "'a: -\u{2028}  b'"),
        ("a: -\u{2028}  b", "\"a: -\\L  b\""),
        ("a: \u{2028}b", "\"a: \\Lb\""),
        ("a: x\nb", "|-\n  a: x\n  b"),
        ("a: x\n", "|\n  a: x"),
        ("a: x\n\n", "|+\n  a: x\n"),
        ("a: x\n b", "|-\n  a: x\n   b"),
        ("a: x \nb", "\"a: x \\nb\""),
        ("a: x\n\nb", "|-\n  a: x\n\n  b"),
        ("#a", "'#a'"),
        ("a #b", "'a #b'"),
        ("a#b", "a#b"),
        ("- a", "'- a'"),
        ("-a", "-a"),
        (" a", "' a'"),
        ("a ", "'a '"),
        ("a, b", "a, b"),
        ("a:b", "a:b"),
        ("[a", "'[a'"),
        ("---a", "'---a'"),
        // Each one thing that rules out plain.
        ("x:", "'x:'"),
        ("-", "'-'"),
        ("a\tb", "\"a\\tb\""),
        ("a\u{1}b", "\"a\\x01b\""),
        ("a\u{2028}b", "'a\u{2028}  b'"),
        ("\u{2028}a", "'\u{2028}  a'"),
        // A tab rules out quotes but not a literal block.
        ("a\tb\nc", "|-\n  a\tb\n  c"),
        // The indentation indicator, for a first line starting with a
        // space or a break.
        (" a\nb", "|2-\n   a\n  b"),
        ("\na", "|2-\n\n  a"),
        // Every escape of a double-quoted scalar.
        (
            "\t\u{0}\u{7}\u{8}\u{b}\u{c}\u{1b}\"\\\u{85}\u{2029}\u{a0}",
            "\"\\t\\0\\a\\b\\v\\f\\e\\\"\\\\\\N\\P\u{a0}\"",
        ),
    ] {
        assert_eq!(yaml_message(s), encoded, "{s:?}");
    }
}

#[test]
fn test_a_toml_string_is_go_tomls() {
    for (s, encoded) in [
        ("unknown flag: --bogus", "'unknown flag: --bogus'"),
        ("a\"b", "'a\"b'"),
        ("a'b", "\"a'b\""),
        ("a\tb", "\"a\\tb\""),
        ("a\nb\r\u{8}\u{c}", "\"a\\nb\\r\\b\\f\""),
        ("a'\"\\", "\"a'\\\"\\\\\""),
        ("a\u{1}\u{7f}", "\"a\\u0001\\u007F\""),
        ("\u{e9}", "'\u{e9}'"),
    ] {
        assert_eq!(toml_string(s), encoded, "{s:?}");
    }
}

#[test]
fn test_to_lower_is_gos_strings_to_lower() {
    for (s, lowered) in [
        ("", ""),
        ("GIT.EXE", "git.exe"),
        ("Git", "git"),
        ("already", "already"),
        ("\u{c9}COLE", "\u{e9}cole"),
        // The dotted capital I: Go's simple mapping, one for one.
        ("G\u{130}T", "git"),
        // Sigma: never the final form.
        ("\u{3a3}A\u{3a3}", "\u{3c3}a\u{3c3}"),
        // Kelvin and Angstrom signs: their simple mappings.
        ("\u{212a}", "k"),
        ("\u{212b}", "\u{e5}"),
        ("\u{1c5}", "\u{1c6}"),
        ("C:\\Program Files", "c:\\program files"),
    ] {
        assert_eq!(to_lower(s), lowered, "{s:?}");
    }
}
