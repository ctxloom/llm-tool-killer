//! `state.json` as Go ltk 0.7 writes and reads it: `{"pending": {<key>:
//! {"not_before": N, "expiry": N}}}`, written as `json.MarshalIndent(s, "",
//! "  ")` writes it (two-space indent, keys in order, no final newline),
//! and read as `json.Unmarshal` reads it (a key matches its field in any
//! case, `null` leaves a field alone, an unknown key is ignored, a number
//! that is no int64 is an error).

use std::collections::BTreeMap;

use confirm_policy::Band;
/// The held bands, by key.
pub type Pending = BTreeMap<String, Band>;

/// The bands `text` holds, or why it does not decode.
pub fn read(_text: &str) -> Result<Pending, String> {
    Ok(Pending::new())
}

/// The bytes Go's `Save` writes for `pending`.
pub fn write(_pending: &Pending) -> String {
    String::new()
}
