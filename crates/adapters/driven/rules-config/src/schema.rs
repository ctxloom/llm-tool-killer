//! A JSON Schema for each generation of the config (`ltk config schema`),
//! JSON Schema 2020-12, so an editor can check `.ltk/config.yaml` as it is
//! written.
//!
//! - **Generation 2** (current) is the strict schema: only the keys the rule
//!   language has, and a `schema_version` of 2.
//! - **Generation 1** adds the shapes that were removed, which the reader
//!   migrates (see [`crate::generations`]): a scalar `match.command` or
//!   `match.path`, `min_operands`, `unless_arg_contains`, and a `path` in a
//!   command rule; each marked `deprecated`.
//! - **Generation 0** is generation 1 without a required stamp, and the
//!   extension's `version`.
//!
//! The schemas are written here by hand, and held to the reader by this
//! crate's tests (each declared key is read, each undeclared one refused,
//! each listed word accepted) and to the committed snapshot of each in
//! `fixtures/schema/`.

use std::ops::RangeInclusive;

use serde_json::{json, Map, Value};

use crate::{CURRENT, OLDEST};

/// The generations with a schema: those the reader reads.
pub const GENERATIONS: RangeInclusive<u32> = OLDEST..=CURRENT;

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";

/// The shells a rule or the defaults name.
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "mksh", "pwsh", "cmd"];

/// The schema of generation `generation`, or none when it is not one the
/// reader reads.
pub fn schema(generation: u32) -> Option<Value> {
    GENERATIONS
        .contains(&generation)
        .then(|| document(generation))
}

fn strings(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn seconds(description: &str) -> Value {
    json!({"type": ["integer", "string"], "minimum": 0, "description": description})
}

fn words(list: &[&str], description: &str) -> Value {
    json!({"type": "string", "enum": list, "description": description})
}

/// `value` marked as a shape a later generation removed.
fn deprecated(mut value: Value, replaced_by: &str) -> Value {
    if let Value::Object(map) = &mut value {
        map.insert("deprecated".to_string(), Value::Bool(true));
        let description = map
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default();
        map.insert(
            "description".to_string(),
            Value::String(format!(
                "{description} Removed from generation 2: {replaced_by}"
            )),
        );
    }
    value
}

/// A scalar or a list of strings, as the older generations read it.
fn one_or_many(description: &str) -> Value {
    json!({
        "oneOf": [{"type": "string"}, {"type": "array", "items": {"type": "string"}}],
        "description": description,
    })
}

/// The keys every rule has, its `match` named.
fn rule(properties: Vec<(&str, Value)>, mode: &[&str]) -> Value {
    let mut all = Map::new();
    all.insert(
        "id".into(),
        text("The rule's name: unique, shown in a denial."),
    );
    all.insert(
        "action".into(),
        words(
            &["allow", "deny"],
            "deny (the default) blocks; allow exempts a call a later deny would block.",
        ),
    );
    all.insert(
        "message".into(),
        text("What the agent is told when the rule fires. A deny needs a message or a suggest."),
    );
    all.insert("suggest".into(), text("What to run instead."));
    all.insert(
        "mode".into(),
        words(
            mode,
            "enable (the default), disable, or confirm: block the first time, allow a repeat after the delay and within the window.",
        ),
    );
    all.insert(
        "window_seconds".into(),
        seconds("A confirm rule's window, at most 30; the defaults' when unset."),
    );
    all.insert(
        "delay_seconds".into(),
        seconds("A confirm rule's delay, below the window; the defaults' when unset."),
    );
    for (key, value) in properties {
        all.insert(key.to_string(), value);
    }
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["id"],
        "properties": all,
    })
}

fn command_match(lenient: bool) -> Value {
    let command = if lenient {
        deprecated(
            one_or_many("The program, then its operands: anchored regular expressions, in order."),
            "write a list; a scalar is its words, escaped.",
        )
    } else {
        strings("The program, then its operands: anchored regular expressions, in order.")
    };
    let mut properties = Map::new();
    properties.insert("command".into(), command);
    properties.insert(
        "align".into(),
        words(
            &["subsequence", "prefix", "exact"],
            "How the command's patterns line up with the call's words: a deny rule takes subsequence (the default), an allow rule prefix or exact.",
        ),
    );
    properties.insert(
        "args_any".into(),
        strings("Some argument meets one of these patterns."),
    );
    properties.insert(
        "args_all".into(),
        strings("Every pattern is met by some argument."),
    );
    properties.insert(
        "unless".into(),
        strings("No argument meets any of these patterns."),
    );
    properties.insert(
        "backgrounded".into(),
        json!({"type": "boolean", "description": "Only a command that runs detached."}),
    );
    properties.insert(
        "shells".into(),
        json!({
            "type": "array",
            "items": {"type": "string", "enum": SHELLS},
            "description": "Only calls parsed as these shells.",
        }),
    );
    if lenient {
        properties.insert(
            "min_operands".into(),
            deprecated(
                json!({"type": "integer", "minimum": 0, "description": "At least this many operands."}),
                "append one '.*' operand pattern to command per operand.",
            ),
        );
        properties.insert(
            "unless_arg_contains".into(),
            deprecated(
                strings("No argument contains one of these texts."),
                "use unless with a pattern like '.*text.*'.",
            ),
        );
        properties.insert(
            "path".into(),
            deprecated(
                one_or_many("A file-edit rule's globs."),
                "a file-edit rule is its own kind: move it under path_rules.",
            ),
        );
    }
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": "What a shell command must be for the rule to fire.",
        "properties": properties,
    })
}

fn path_match(lenient: bool) -> Value {
    let path = if lenient {
        deprecated(
            one_or_many("Globs the edited file's path must meet."),
            "write a list.",
        )
    } else {
        strings("Globs the edited file's path must meet: *, ?, [..], {a,b} and **; a trailing slash is a whole subtree; @submodules is every path in .gitmodules.")
    };
    json!({
        "type": "object",
        "additionalProperties": false,
        "description": "What a file edit must be for the rule to fire.",
        "properties": {"path": path},
    })
}

fn document(generation: u32) -> Value {
    let lenient = generation < CURRENT;
    let mut properties = Map::new();
    if generation == 0 {
        properties.insert(
            "version".into(),
            deprecated(
                json!({"description": "The extension's version key."}),
                "it is no stamp; the generation is schema_version.",
            ),
        );
    }
    let stamp = if generation == 0 {
        json!({"enum": [0], "description": "The config's generation; unstamped is generation 0."})
    } else {
        json!({"const": generation, "description": "The config's generation."})
    };
    properties.insert("schema_version".into(), stamp);
    let mut defaults = json!({
        "type": "object",
        "additionalProperties": false,
        "description": "What applies when no rule says.",
        "properties": {
            "shell": words(&SHELLS, "The shell a call is parsed as when its tool names none."),
            "on_parse_error": words(&["allow", "deny"], "What a command that does not parse is decided as."),
            "repeat_window_seconds": seconds("The default window of a confirm rule, at most 30."),
            "repeat_delay_seconds": seconds("The default delay of a confirm rule, below its window."),
        },
    });
    // Go 0.7's schema has no denial log: the key is the current generation's.
    if !lenient {
        defaults["properties"]["log_denials"] = json!({
            "type": "boolean",
            "description": "Append each denial to .ltk/denials.jsonl beside the state file (read it with `ltk log`). The command is masked and cut at 200 characters. Off unless written.",
        });
    }
    properties.insert("defaults".into(), defaults);
    let command_rule = rule(
        vec![("match", command_match(lenient))],
        &["enable", "disable", "confirm"],
    );
    properties.insert(
        "rules".into(),
        json!({
            "type": "array",
            "description": "Command rules, matched against every parsed shell command.",
            "items": command_rule,
        }),
    );
    properties.insert(
        "path_rules".into(),
        json!({
            "type": "array",
            "description": "File rules, matched against the target of a file-editing tool.",
            "items": rule(vec![("match", path_match(lenient))], &["enable", "disable"]),
        }),
    );
    let mut schema = json!({
        "$schema": DRAFT,
        "title": format!("ltk config, generation {generation}"),
        "type": "object",
        "additionalProperties": false,
        "properties": properties,
    });
    if generation > 0 {
        schema["required"] = json!(["schema_version"]);
    }
    schema
}

#[cfg(test)]
#[path = "schema.test.rs"]
mod tests;
