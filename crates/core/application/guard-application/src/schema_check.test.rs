//! The checker refuses what a schema refuses, so a passing answer means
//! something.

use serde_json::json;

use super::conforms;

fn schema() -> serde_json::Value {
    json!({
        "type": "object",
        "required": ["a"],
        "additionalProperties": false,
        "properties": {
            "a": {"type": ["integer", "null"], "minimum": 1},
            "b": {"$ref": "#/$defs/list"},
            "c": {"const": 1},
            "d": {"oneOf": [{"enum": ["x"]}, {"enum": ["y"]}]}
        },
        "$defs": {"list": {"type": "array", "items": {"type": "string"}}}
    })
}

fn verdict(instance: serde_json::Value) -> Result<(), String> {
    let schema = schema();
    conforms(&schema, &schema, &instance)
}

#[test]
fn test_a_conforming_instance_passes() {
    assert_eq!(
        verdict(json!({"a": 2, "b": ["x"], "c": 1, "d": "y"})),
        Ok(())
    );
    assert_eq!(verdict(json!({"a": null})), Ok(()));
}

#[test]
fn test_each_kind_of_nonconformance_is_refused() {
    for bad in [
        json!({}),
        json!({"a": 0}),
        json!({"a": "x"}),
        json!({"a": 1, "z": 1}),
        json!({"a": 1, "b": [1]}),
        json!({"a": 1, "c": 2}),
        json!({"a": 1, "d": "w"}),
        json!([]),
    ] {
        assert!(verdict(bad.clone()).is_err(), "{bad}");
    }
}
