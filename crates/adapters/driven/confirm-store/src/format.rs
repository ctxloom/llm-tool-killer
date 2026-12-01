//! `state.json` as Go ltk 0.7 writes and reads it: `{"pending": {<key>:
//! {"not_before": N, "expiry": N}}}`, written as `json.MarshalIndent(s, "",
//! "  ")` writes it (two-space indent, keys in order, no final newline),
//! and read as `json.Unmarshal` reads it (a key matches its field in any
//! case, `null` leaves a field alone, an unknown key is ignored, a number
//! that is no int64 is an error).

use std::collections::BTreeMap;

use confirm_policy::Band;
use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

/// The held bands, by key.
pub type Pending = BTreeMap<String, Band>;

/// A JSON value, its objects' members in document order.
enum Node {
    Object(Vec<(String, Node)>),
    Null,
    /// A number that is an int64.
    Int(i64),
    /// Anything else: its kind, for the refusal's words.
    Other(&'static str),
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Node, D::Error> {
        struct Ordered;
        impl<'de> Visitor<'de> for Ordered {
            type Value = Node;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON value")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut members = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Node>()? {
                    members.push((key, value));
                }
                Ok(Node::Object(members))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Node, A::Error> {
                while seq.next_element::<Node>()?.is_some() {}
                Ok(Node::Other("array"))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Node, E> {
                Ok(Node::Null)
            }

            fn visit_bool<E: de::Error>(self, _: bool) -> Result<Node, E> {
                Ok(Node::Other("bool"))
            }

            fn visit_i64<E: de::Error>(self, n: i64) -> Result<Node, E> {
                Ok(Node::Int(n))
            }

            fn visit_u64<E: de::Error>(self, n: u64) -> Result<Node, E> {
                // Past int64, as Go's decoder refuses it.
                Ok(i64::try_from(n).map_or(Node::Other("number"), Node::Int))
            }

            fn visit_f64<E: de::Error>(self, _: f64) -> Result<Node, E> {
                Ok(Node::Other("number"))
            }

            fn visit_str<E: de::Error>(self, _: &str) -> Result<Node, E> {
                Ok(Node::Other("string"))
            }
        }
        deserializer.deserialize_any(Ordered)
    }
}

impl Node {
    fn kind(&self) -> &'static str {
        match self {
            Node::Object(_) => "object",
            Node::Null => "null",
            Node::Int(_) => "number",
            Node::Other(kind) => kind,
        }
    }
}

/// The bands `text` holds, or why it does not decode.
pub fn read(text: &str) -> Result<Pending, String> {
    let top: Node = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut pending = Pending::new();
    let members = match top {
        Node::Object(members) => members,
        // `null` is no object and no error: nothing is held.
        Node::Null => return Ok(pending),
        other => {
            return Err(format!(
                "json: cannot unmarshal {} into Go value of type state.storeDoc",
                other.kind()
            ))
        }
    };
    for (key, value) in members {
        if !key.eq_ignore_ascii_case("pending") {
            continue;
        }
        match value {
            Node::Null => pending.clear(),
            Node::Object(entries) => {
                for (key, entry) in entries {
                    pending.insert(key, band(entry)?);
                }
            }
            other => {
                return Err(format!(
                    "json: cannot unmarshal {} into Go struct field storeDoc.pending of type map[string]state.pending",
                    other.kind()
                ))
            }
        }
    }
    Ok(pending)
}

/// One entry: an object of two ints, a field left out being 0, `null`
/// being the zero entry.
fn band(entry: Node) -> Result<Band, String> {
    let mut band = Band {
        not_before: 0,
        expiry: 0,
    };
    let members = match entry {
        Node::Object(members) => members,
        Node::Null => return Ok(band),
        other => {
            return Err(format!(
            "json: cannot unmarshal {} into Go struct field storeDoc.pending of type state.pending",
            other.kind()
        ))
        }
    };
    for (key, value) in members {
        let field = match key.to_ascii_lowercase().as_str() {
            "not_before" => &mut band.not_before,
            "expiry" => &mut band.expiry,
            _ => continue,
        };
        match value {
            Node::Int(n) => *field = n,
            Node::Null => {}
            other => {
                return Err(format!(
                    "json: cannot unmarshal {} into Go struct field pending.{} of type int64",
                    other.kind(),
                    key.to_ascii_lowercase()
                ))
            }
        }
    }
    Ok(band)
}

/// The bytes Go's `Save` writes for `pending`.
pub fn write(pending: &Pending) -> String {
    if pending.is_empty() {
        return "{\n  \"pending\": {}\n}".to_string();
    }
    let entries: Vec<String> = pending
        .iter()
        .map(|(key, band)| {
            format!(
                "    {}: {{\n      \"not_before\": {},\n      \"expiry\": {}\n    }}",
                go_text::json_string(key),
                band.not_before,
                band.expiry
            )
        })
        .collect();
    format!("{{\n  \"pending\": {{\n{}\n  }}\n}}", entries.join(",\n"))
}
