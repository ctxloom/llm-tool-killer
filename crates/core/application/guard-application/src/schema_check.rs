//! A small JSON Schema checker for the tests: the keywords the committed
//! schemas use (`$ref` into `$defs`, `type`, `const`, `enum`, `required`,
//! `properties`, `additionalProperties: false`, `items`, `oneOf`,
//! `minimum`, `pattern` of the plain `^[a-z][a-z0-9-]*$` shape), so an
//! answer is held to its schema with no schema crate in the build.

use serde_json::Value;

/// Why `instance` does not conform to `schema`, or `Ok`.
pub fn conforms(root: &Value, schema: &Value, instance: &Value) -> Result<(), String> {
    check(root, schema, instance, "$")
}

fn check(root: &Value, schema: &Value, instance: &Value, at: &str) -> Result<(), String> {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        let name = reference
            .strip_prefix("#/$defs/")
            .ok_or_else(|| format!("{at}: a $ref this checker does not read: {reference}"))?;
        let target = root
            .get("$defs")
            .and_then(|d| d.get(name))
            .ok_or_else(|| format!("{at}: no definition {name}"))?;
        return check(root, target, instance, at);
    }
    if let Some(expected) = schema.get("const") {
        if expected != instance {
            return Err(format!("{at}: want {expected}, got {instance}"));
        }
    }
    if let Some(Value::Array(allowed)) = schema.get("enum") {
        if !allowed.contains(instance) {
            return Err(format!("{at}: {instance} is none of {allowed:?}"));
        }
    }
    if let Some(types) = schema.get("type") {
        let names: Vec<&str> = match types {
            Value::String(name) => vec![name.as_str()],
            Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        if !names.iter().any(|name| is_type(name, instance)) {
            return Err(format!("{at}: {instance} is not of type {names:?}"));
        }
    }
    if let (Some(minimum), Some(n)) = (
        schema.get("minimum").and_then(Value::as_i64),
        instance.as_i64(),
    ) {
        if n < minimum {
            return Err(format!("{at}: {n} is below {minimum}"));
        }
    }
    if let (Some("^[a-z][a-z0-9-]*$"), Some(text)) = (
        schema.get("pattern").and_then(Value::as_str),
        instance.as_str(),
    ) {
        let mut chars = text.chars();
        let ok = chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !ok {
            return Err(format!("{at}: {text:?} does not match the pattern"));
        }
    }
    if let Some(Value::Array(options)) = schema.get("oneOf") {
        let matching = options
            .iter()
            .filter(|option| check(root, option, instance, at).is_ok())
            .count();
        if matching != 1 {
            return Err(format!("{at}: matches {matching} of oneOf, not 1"));
        }
    }
    if let Value::Object(object) = instance {
        if let Some(Value::Array(required)) = schema.get("required") {
            for name in required.iter().filter_map(Value::as_str) {
                if !object.contains_key(name) {
                    return Err(format!("{at}: missing {name}"));
                }
            }
        }
        let properties = schema.get("properties").and_then(Value::as_object);
        for (name, value) in object {
            match properties.and_then(|p| p.get(name)) {
                Some(property) => check(root, property, value, &format!("{at}.{name}"))?,
                None if schema.get("additionalProperties") == Some(&Value::Bool(false)) => {
                    return Err(format!("{at}: unexpected {name}"));
                }
                None => {}
            }
        }
    }
    if let (Value::Array(items), Some(schema)) = (instance, schema.get("items")) {
        for (i, item) in items.iter().enumerate() {
            check(root, schema, item, &format!("{at}[{i}]"))?;
        }
    }
    Ok(())
}

fn is_type(name: &str, instance: &Value) -> bool {
    match name {
        "string" => instance.is_string(),
        "integer" => instance.is_i64() || instance.is_u64(),
        "boolean" => instance.is_boolean(),
        "null" => instance.is_null(),
        "array" => instance.is_array(),
        "object" => instance.is_object(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "schema_check.test.rs"]
mod tests;
