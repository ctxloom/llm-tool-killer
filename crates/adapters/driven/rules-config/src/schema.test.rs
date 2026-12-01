//! The schemas: each generation's is the committed snapshot, and agrees
//! with what the reader takes (a declared key is read, an undeclared one
//! refused, each enum value is a value the rule language accepts).

use std::path::{Path, PathBuf};

use coded_diagnostic::Diagnostic;
use file_system::{Fs, Perms};
use serde_json::Value;

use super::{schema, GENERATIONS};
use crate::tests::{parse, refused};

/// The crate's own directory, through the seam.
fn crate_dir() -> file_system::Os {
    file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR"))).expect("the crate dir")
}

/// Where the committed snapshot of generation `n`'s schema is, as `ltk
/// config schema` prints it. `LTK_UPDATE_SNAPSHOTS=1` writes the current
/// schemas instead of comparing, to review in the diff.
fn snapshot_path(n: u32) -> PathBuf {
    PathBuf::from(format!("fixtures/schema/generation-{n}.json"))
}

#[test]
fn test_the_generations_with_a_schema_are_the_ones_read() {
    assert_eq!(GENERATIONS, crate::OLDEST..=crate::CURRENT);
    assert!(schema(crate::CURRENT + 1).is_none());
}

#[test]
fn test_each_generations_schema_is_its_committed_snapshot() {
    for n in GENERATIONS {
        let printed = format!(
            "{}\n",
            serde_json::to_string_pretty(&schema(n).expect("a schema")).expect("JSON")
        );
        let fs = crate_dir();
        if std::env::var_os("LTK_UPDATE_SNAPSHOTS").is_some() {
            fs.create_dir_all(Path::new("fixtures/schema"), os::Mode::DIR)
                .expect("the directory");
            fs.write_atomic(
                &snapshot_path(n),
                printed.as_bytes(),
                Perms::Exact(os::Mode::FILE),
            )
            .expect("the snapshot");
        }
        let committed = fs
            .read_to_string(&snapshot_path(n))
            .expect("a committed snapshot");
        assert_eq!(printed, committed, "generation {n}");
    }
}

#[test]
fn test_a_schema_is_json_schema_2020_12_naming_its_generation() {
    for n in GENERATIONS {
        let schema = schema(n).expect("a schema");
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        assert!(
            schema["title"]
                .as_str()
                .is_some_and(|title| title.contains(&format!("generation {n}"))),
            "{n}: {}",
            schema["title"]
        );
    }
}

/// The YAML placing `body` (indented under the key) at `location`, stamped
/// `n` where `n` is a stamped generation.
fn document(n: u32, location: &str, body: &str) -> String {
    let stamp = if n == 0 {
        String::new()
    } else {
        format!("schema_version: {n}\n")
    };
    let item = "  - id: a\n    message: no\n";
    match location {
        "root" => format!("{stamp}{body}"),
        "defaults" => format!("{stamp}defaults:\n  {body}"),
        "rules" => format!("{stamp}rules:\n{item}    {body}"),
        "rules.match" => format!("{stamp}rules:\n{item}    match: {{{body}}}\n"),
        "path_rules" => format!("{stamp}path_rules:\n{item}    {body}"),
        "path_rules.match" => format!("{stamp}path_rules:\n{item}    match: {{{body}}}\n"),
        other => panic!("{other}"),
    }
}

/// The schema node at `location`: where its `properties` are.
fn node<'a>(schema: &'a Value, location: &str) -> &'a Value {
    let rule = |list: &str| &schema["properties"][list]["items"];
    match location {
        "root" => schema,
        "defaults" => &schema["properties"]["defaults"],
        "rules" => rule("rules"),
        "rules.match" => &rule("rules")["properties"]["match"],
        "path_rules" => rule("path_rules"),
        "path_rules.match" => &rule("path_rules")["properties"]["match"],
        other => panic!("{other}"),
    }
}

/// A value of a declared property's type, as YAML flow text.
fn sample(property: &Value) -> String {
    let kinds = match &property["type"] {
        Value::String(kind) => vec![kind.as_str()],
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => vec![],
    };
    if let Some(first) = property["enum"].as_array().and_then(|e| e.first()) {
        return first.as_str().expect("an enum of words").to_string();
    }
    if let Some(any) = property["oneOf"].as_array().and_then(|o| o.first()) {
        return sample(any);
    }
    match kinds.first().copied() {
        Some("object") => "{}".to_string(),
        // A list of rules holds no string.
        Some("array") if property["items"]["type"] == "object" => "[]".to_string(),
        Some("array") => "[x]".to_string(),
        Some("integer") => "1".to_string(),
        Some("boolean") => "true".to_string(),
        _ => "x".to_string(),
    }
}

// Every key a schema declares at a place is a key the reader takes there:
// a document holding it is never refused as holding an unknown key; and a
// key it does not declare is.
#[test]
fn test_a_schema_declares_the_keys_the_reader_takes() {
    for n in GENERATIONS {
        let schema = schema(n).expect("a schema");
        for location in [
            "root",
            "defaults",
            "rules",
            "rules.match",
            "path_rules",
            "path_rules.match",
        ] {
            let properties = node(&schema, location)["properties"]
                .as_object()
                .unwrap_or_else(|| panic!("{n} {location}: no properties"));
            for (key, property) in properties {
                if ["id", "message", "match", "schema_version"].contains(&key.as_str()) {
                    // Placed by the document itself.
                    continue;
                }
                let body = if location.ends_with("match") {
                    format!("{key}: {}", sample(property))
                } else {
                    format!("{key}: {}\n", sample(property))
                };
                let text = document(n, location, &body);
                let verdict = parse(None, &text)
                    .err()
                    .map(|e| e.problem.code().to_string());
                assert_ne!(
                    verdict.as_deref(),
                    Some("rules-config-decode"),
                    "generation {n} {location}: declared `{key}` is not read:\n{text}"
                );
            }
            let text = document(
                n,
                location,
                &if location.ends_with("match") {
                    "bogus: 1".to_string()
                } else {
                    "bogus: 1\n".to_string()
                },
            );
            assert_eq!(
                refused(&text),
                "rules-config-decode",
                "generation {n} {location}: an undeclared key is read:\n{text}"
            );
        }
    }
}

/// A whole valid document of generation 2 with `{w}` where an enum's word
/// goes, for each place the current schema lists words.
const WORD_PLACES: [(&str, &str, &str); 7] = [
    (
        "rules",
        "action",
        "rules:\n  - id: a\n    message: no\n    match: {command: [git]}\n    action: {w}\n",
    ),
    (
        "rules",
        "mode",
        "rules:\n  - id: a\n    message: no\n    match: {command: [git]}\n    mode: {w}\n",
    ),
    (
        "path_rules",
        "action",
        "path_rules:\n  - id: p\n    message: no\n    match: {path: [x]}\n    action: {w}\n",
    ),
    (
        "path_rules",
        "mode",
        "path_rules:\n  - id: p\n    message: no\n    match: {path: [x]}\n    mode: {w}\n",
    ),
    (
        "rules.match",
        "align",
        "rules:\n  - id: a\n    action: {a}\n    message: no\n    match: {command: [git], align: {w}}\n",
    ),
    ("defaults", "shell", "defaults:\n  shell: {w}\n"),
    (
        "defaults",
        "on_parse_error",
        "defaults:\n  on_parse_error: {w}\n",
    ),
];

// The words a schema lists are the words the rule language takes: each
// listed word is accepted where it is listed, and one that is not listed
// is refused.
#[test]
fn test_every_enum_word_a_schema_lists_is_a_word_the_language_accepts() {
    let schema = schema(crate::CURRENT).expect("a schema");
    for (location, key, template) in WORD_PLACES {
        let words = node(&schema, location)["properties"][key]["enum"]
            .as_array()
            .unwrap_or_else(|| panic!("{location}.{key}: no enum"));
        assert!(!words.is_empty(), "{location}.{key}");
        // A confirm rule takes its window from the defaults.
        let defaults = if location == "defaults" {
            ""
        } else {
            "defaults:\n  repeat_window_seconds: 10\n"
        };
        // An alignment is judged against the rule's action: a word is
        // listed when some action takes it.
        let actions: &[&str] = if template.contains("{a}") {
            &["deny", "allow"]
        } else {
            &[""]
        };
        let verdict = |word: &str| -> Result<(), Vec<String>> {
            let refusals: Vec<String> = actions
                .iter()
                .filter_map(|action| {
                    let text = format!(
                        "schema_version: 2\n{defaults}{}",
                        template.replace("{w}", word).replace("{a}", action)
                    );
                    parse(None, &text).err().map(|e| format!("{action}: {e}"))
                })
                .collect();
            if refusals.len() < actions.len() {
                Ok(())
            } else {
                Err(refusals)
            }
        };
        for word in words {
            let word = word.as_str().expect("a word");
            if let Err(refusals) = verdict(word) {
                panic!("{location}.{key}: {word} is refused: {refusals:?}");
            }
        }
        assert!(verdict("bogus").is_err(), "{location}.{key}");
    }
}

// Generation 2 is strict where the older generations are lenient: only it
// has no removed shape.
#[test]
fn test_the_older_generations_declare_the_removed_shapes_and_the_current_does_not() {
    let current = schema(crate::CURRENT).expect("a schema");
    for key in ["min_operands", "unless_arg_contains", "path"] {
        assert!(node(&current, "rules.match")["properties"][key].is_null());
        for n in [0, 1] {
            let old = schema(n).expect("a schema");
            assert!(
                node(&old, "rules.match")["properties"][key].is_object(),
                "{n} {key}"
            );
        }
    }
    assert!(node(&schema(0).unwrap(), "root")["properties"]["version"].is_object());
    assert!(node(&schema(1).unwrap(), "root")["properties"]["version"].is_null());
    assert!(node(&current, "root")["properties"]["version"].is_null());
}

// `log_denials` is declared where it is read: the current generation.
#[test]
fn test_log_denials_is_declared_from_the_current_generation_only() {
    for n in GENERATIONS {
        let schema = schema(n).expect("a schema");
        let property = &node(&schema, "defaults")["properties"]["log_denials"];
        if n == crate::CURRENT {
            assert_eq!(property["type"], "boolean", "{n}");
        } else {
            assert!(property.is_null(), "{n}");
        }
    }
}
