//! Go's `CanonicalJSON`: keys sorted at every depth, two-space indent, a
//! trailing newline, a number as it was written, and a string escaped as
//! Go's encoder escapes it for HTML.

use serde_json::Value;

/// `value` as Go ctxloom writes a settings file.
pub(crate) fn canonical(_value: &Value) -> Vec<u8> {
    todo!()
}

#[cfg(test)]
#[path = "canonical.test.rs"]
mod tests;
