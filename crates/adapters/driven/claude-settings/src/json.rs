//! JSON as Go's decoder reads it into an untyped document with `UseNumber`:
//! a number is kept as the text it was written as (so a rewrite changes no
//! value of the user's), an object is a map whose keys sort as bytes, and
//! the words of a refusal are Go's own.
//!
//! One value is read, and what follows it is ignored, as `Decoder.Decode`
//! leaves it.

use std::collections::BTreeMap;

/// A JSON value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    /// The number as it was written.
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        self.as_object()?.get(key)
    }

    pub(crate) fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Object(map) => Some(map),
            _ => None,
        }
    }

    pub(crate) fn as_object_mut(&mut self) -> Option<&mut BTreeMap<String, Json>> {
        match self {
            Json::Object(map) => Some(map),
            _ => None,
        }
    }

    pub(crate) fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }

    /// What Go says a value is when it cannot be an object:
    /// "json: cannot unmarshal <this> into Go value of type ...".
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Json::Null => "null",
            Json::Bool(_) => "bool",
            Json::Number(_) => "number",
            Json::String(_) => "string",
            Json::Array(_) => "array",
            Json::Object(_) => "object",
        }
    }
}

/// How deep a value may nest. Go's decoder allows ten thousand; a settings
/// file is a few levels deep, and a reader that recurses must not be handed
/// a stack's worth.
const MAX_DEPTH: usize = 1_000;

/// The first value of `text`, or Go's account of why there is none.
pub(crate) fn parse(text: &[u8]) -> Result<Json, String> {
    let mut reader = Reader { text, at: 0 };
    reader.skip_space();
    reader.value(0)
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

/// What a refusal says it was looking for or in.
type Context = &'static str;

const BEGINNING_OF_VALUE: Context = "looking for beginning of value";
const BEGINNING_OF_KEY: Context = "looking for beginning of object key string";
const AFTER_KEY: Context = "after object key";
const AFTER_PAIR: Context = "after object key:value pair";
const AFTER_ELEMENT: Context = "after array element";

/// A byte as Go's `quoteChar` shows it.
fn quote_char(byte: u8) -> String {
    match byte {
        b'\'' => "'\\''".to_string(),
        b'"' => "'\"'".to_string(),
        b'\n' => "'\\n'".to_string(),
        b'\r' => "'\\r'".to_string(),
        b'\t' => "'\\t'".to_string(),
        0x20..=0x7e => format!("'{}'", char::from(byte)),
        // A byte is the rune of its value: printable where Unicode says so.
        0xa1..=0xff if byte != 0xad => format!("'{}'", char::from(byte)),
        _ => format!("'\\x{byte:02x}'"),
    }
}

impl Reader<'_> {
    fn skip_space(&mut self) {
        while matches!(self.text.get(self.at), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn invalid(&self, byte: u8, context: &str) -> String {
        format!("invalid character {} {context}", quote_char(byte))
    }

    /// A refusal at the next byte, or the end of the text.
    fn refuse(&self, context: &str) -> String {
        match self.peek() {
            Some(byte) => self.invalid(byte, context),
            None => "unexpected EOF".to_string(),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_DEPTH {
            return Err("exceeded max depth".to_string());
        }
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.refuse(BEGINNING_OF_VALUE)),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        for (i, expected) in word.bytes().enumerate().skip(1) {
            match self.text.get(self.at + i) {
                Some(&b) if b == expected => {}
                Some(&b) => {
                    return Err(self.invalid(
                        b,
                        &format!("in literal {word} (expecting {})", quote_char(expected)),
                    ))
                }
                None => return Err("unexpected EOF".to_string()),
            }
        }
        self.at += word.len();
        Ok(value)
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(self.refuse("in numeric literal")),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return Err(self.refuse("after decimal point in numeric literal"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                return Err(self.refuse("in exponent of numeric literal"));
            }
        }
        let text = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
        Ok(Json::Number(text))
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut code = 0;
        for _ in 0..4 {
            match self.peek() {
                Some(b) if b.is_ascii_hexdigit() => {
                    code = code * 16 + char::from(b).to_digit(16).unwrap_or(0);
                    self.at += 1;
                }
                _ => return Err(self.refuse("in \\u hexadecimal character escape")),
            }
        }
        Ok(code)
    }

    /// A string, as Go reads it: a lone surrogate escape or a byte that is
    /// no UTF-8 is the replacement character.
    fn string(&mut self) -> Result<String, String> {
        self.at += 1;
        let mut bytes = Vec::new();
        loop {
            let Some(byte) = self.peek() else {
                return Err("unexpected EOF".to_string());
            };
            self.at += 1;
            match byte {
                b'"' => break,
                b'\\' => self.escape(&mut bytes)?,
                0..=0x1f => {
                    self.at -= 1;
                    return Err(self.invalid(byte, "in string literal"));
                }
                _ => bytes.push(byte),
            }
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn escape(&mut self, bytes: &mut Vec<u8>) -> Result<(), String> {
        let Some(byte) = self.peek() else {
            return Err("unexpected EOF".to_string());
        };
        self.at += 1;
        let plain = match byte {
            b'"' | b'\\' | b'/' => byte,
            b'b' => 0x8,
            b'f' => 0xc,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                let mut code = self.hex4()?;
                // A high surrogate and a `\u` low one make one character.
                if (0xd800..0xdc00).contains(&code) {
                    let saved = self.at;
                    let low = (self.text.get(self.at) == Some(&b'\\')
                        && self.text.get(self.at + 1) == Some(&b'u'))
                    .then(|| {
                        self.at += 2;
                        self.hex4()
                    });
                    match low {
                        Some(Ok(low)) if (0xdc00..0xe000).contains(&low) => {
                            code = 0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                        }
                        _ => self.at = saved,
                    }
                }
                let c = char::from_u32(code).unwrap_or('\u{fffd}');
                let mut buffer = [0; 4];
                bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                return Ok(());
            }
            other => {
                self.at -= 1;
                return Err(self.invalid(other, "in string escape code"));
            }
        };
        bytes.push(plain);
        Ok(())
    }

    fn array(&mut self, depth: usize) -> Result<Json, String> {
        self.at += 1;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek() == Some(b']') {
            self.at += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_space();
            items.push(self.value(depth + 1)?);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(self.refuse(AFTER_ELEMENT)),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, String> {
        self.at += 1;
        let mut members = BTreeMap::new();
        self.skip_space();
        if self.peek() == Some(b'}') {
            self.at += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.skip_space();
            if self.peek() != Some(b'"') {
                return Err(self.refuse(BEGINNING_OF_KEY));
            }
            let key = self.string()?;
            self.skip_space();
            if self.peek() != Some(b':') {
                return Err(self.refuse(AFTER_KEY));
            }
            self.at += 1;
            self.skip_space();
            // A key twice is its last value.
            members.insert(key, self.value(depth + 1)?);
            self.skip_space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Json::Object(members));
                }
                _ => return Err(self.refuse(AFTER_PAIR)),
            }
        }
    }
}

#[cfg(test)]
#[path = "json.test.rs"]
mod tests;
