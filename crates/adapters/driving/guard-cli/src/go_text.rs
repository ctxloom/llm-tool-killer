//! Text as Go writes it, where Go ltk's answers carry it: `%q` and `%#q`
//! quoting (strconv), and one string in each structured format clifmt
//! renders its error envelope in (encoding/json, yaml.v3, go-toml v2).
//!
//! Go reads a word as bytes and Rust as UTF-8, so a command line that is
//! not UTF-8 never reaches these (the binary reads it lossily).

/// `s` quoted as Go's `%q` (strconv.Quote): double quotes; `"` and `\`
/// escaped; `\a \b \f \n \r \t \v`; other C0 controls and DEL as `\xNN`;
/// any other character that is not printable as `\uNNNN` or
/// `\UNNNNNNNN`; everything else as it is.
pub(crate) fn quote(s: &str) -> String {
    let _ = s;
    todo!("guard-cli: Go's %q")
}

/// A byte quoted as Go's `%q` quotes an integer: the character with that
/// code point, in single quotes, escaped as strconv.QuoteRune does. pflag
/// names an unknown shorthand this way, a byte at a time, so the first
/// byte of `é` is `'Ã'`.
pub(crate) fn quote_byte(b: u8) -> String {
    let _ = b;
    todo!("guard-cli: Go's %q of a byte")
}

/// Words as Go's `%#q` writes a `[]string`: in brackets, space-separated,
/// each backquoted when strconv.CanBackquote allows and `%q`-quoted
/// otherwise.
pub(crate) fn quote_words(words: &[String]) -> String {
    let _ = words;
    todo!("guard-cli: Go's %#q of words")
}

/// `s` as a JSON string, as encoding/json writes it: `<`, `>`, `&`,
/// U+2028 and U+2029 escaped too.
pub(crate) fn json_string(s: &str) -> String {
    let _ = s;
    todo!("guard-cli: encoding/json's string")
}

/// `message` as yaml.v3 writes a mapping's string value at the top level
/// with clifmt's indent of 2: plain when it can be, else single-quoted,
/// a literal block when it holds a line feed, double-quoted when neither
/// reads back the same. Only for an error's message: text that would
/// read back as another YAML type (`true`, `1.5`, `null`) is not told
/// apart.
pub(crate) fn yaml_message(message: &str) -> String {
    let _ = message;
    todo!("guard-cli: yaml.v3's string")
}

/// `s` as a TOML string, as go-toml v2 writes it: literal (`'...'`) when
/// it can be, else basic (`"..."`) with escapes.
pub(crate) fn toml_string(s: &str) -> String {
    let _ = s;
    todo!("guard-cli: go-toml's string")
}

#[cfg(test)]
#[path = "go_text.test.rs"]
mod tests;
