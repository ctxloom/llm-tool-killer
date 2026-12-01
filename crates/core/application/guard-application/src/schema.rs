//! The JSON Schemas (draft 2020-12) of the two answers, committed beside
//! the types that serialize them: a client validates against these, and
//! the tests hold every answer to them.

/// `ltk config show --format json`.
pub const CONFIG_SHOW: &str = include_str!("../schemas/config-show.schema.json");

/// `ltk config validate --format json`.
pub const CONFIG_VALIDATE: &str = include_str!("../schemas/config-validate.schema.json");

/// `ltk check --format json`.
pub const CHECK: &str = include_str!("../schemas/check.schema.json");

/// `ltk log --format json`.
pub const LOG: &str = include_str!("../schemas/log.schema.json");

/// Why `instance` does not conform to `schema`, one of the committed
/// schemas parsed, or `Ok`.
#[cfg(any(test, feature = "test-support"))]
pub fn conforms(schema: &serde_json::Value, instance: &serde_json::Value) -> Result<(), String> {
    crate::schema_check::conforms(schema, schema, instance)
}
