//! The YAML tree with the place of every key and value: what the config's
//! problems and rules are located by. Scalars carry no value here (the
//! typed decode and the plain tree read those); only where they are.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_saphyr::{Location, Spanned};

/// Where something starts: 1-based line and column, and the characters
/// from the start of the document its text begins and ends at.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) struct Mark {
    pub line: u32,
    pub column: u32,
    /// Character offset of the first character.
    pub from: u64,
    /// Character offset just past the last the reader attributes to it.
    pub to: u64,
}

impl Mark {
    fn of(location: Location) -> Mark {
        let span = location.span();
        Mark {
            line: u32::try_from(location.line()).unwrap_or(u32::MAX),
            column: u32::try_from(location.column()).unwrap_or(u32::MAX),
            from: span.offset(),
            to: span.offset() + span.len(),
        }
    }
}

/// One node of the document.
#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub mark: Mark,
    pub shape: Shape,
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Scalar,
    Seq(Vec<Node>),
    Map(Vec<Entry>),
}

/// One key of a mapping.
#[derive(Clone, Debug)]
pub(crate) struct Entry {
    pub key: String,
    pub key_mark: Mark,
    pub value: Node,
}

/// The tree as the reader hands it, before its places are gathered.
enum Raw {
    Scalar,
    Seq(Vec<Spanned<Raw>>),
    Map(Vec<(Spanned<String>, Spanned<Raw>)>),
}

impl<'de> Deserialize<'de> for Raw {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Raw, D::Error> {
        deserializer.deserialize_any(RawVisitor)
    }
}

struct RawVisitor;

impl<'de> Visitor<'de> for RawVisitor {
    type Value = Raw;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any YAML value")
    }

    fn visit_bool<E>(self, _: bool) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_str<E>(self, _: &str) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_unit<E>(self) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_none<E>(self) -> Result<Raw, E> {
        Ok(Raw::Scalar)
    }

    fn visit_some<D: Deserializer<'de>>(self, deserializer: D) -> Result<Raw, D::Error> {
        Raw::deserialize(deserializer)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Raw, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element::<Spanned<Raw>>()? {
            items.push(item);
        }
        Ok(Raw::Seq(items))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Raw, A::Error> {
        let mut entries = Vec::new();
        while let Some(key) = map.next_key::<Spanned<String>>()? {
            entries.push((key, map.next_value::<Spanned<Raw>>()?));
        }
        Ok(Raw::Map(entries))
    }
}

impl Node {
    fn of(raw: Spanned<Raw>) -> Node {
        let mark = Mark::of(raw.referenced);
        let shape = match raw.value {
            Raw::Scalar => Shape::Scalar,
            Raw::Seq(items) => Shape::Seq(items.into_iter().map(Node::of).collect()),
            Raw::Map(entries) => Shape::Map(
                entries
                    .into_iter()
                    .map(|(key, value)| Entry {
                        key: key.value,
                        key_mark: Mark::of(key.referenced),
                        value: Node::of(value),
                    })
                    .collect(),
            ),
        };
        Node { mark, shape }
    }

    /// The value under `key`, if this is a mapping that has one.
    pub fn get(&self, key: &str) -> Option<&Entry> {
        match &self.shape {
            Shape::Map(entries) => entries.iter().find(|e| e.key == key),
            _ => None,
        }
    }

    /// The elements, if this is a sequence.
    pub fn items(&self) -> &[Node] {
        match &self.shape {
            Shape::Seq(items) => items,
            _ => &[],
        }
    }

    /// The character offset just past the last character of anything under
    /// this node.
    pub fn end(&self) -> u64 {
        let below = match &self.shape {
            Shape::Scalar => 0,
            Shape::Seq(items) => items.iter().map(Node::end).max().unwrap_or(0),
            Shape::Map(entries) => entries
                .iter()
                .map(|e| e.value.end().max(e.key_mark.to))
                .max()
                .unwrap_or(0),
        };
        below.max(self.mark.to)
    }
}

/// The tree of `text`: none for an empty or comment-only document.
pub(crate) fn parse(text: &str) -> Result<Option<Node>, serde_saphyr::Error> {
    Ok(
        serde_saphyr::from_str_with_options::<Option<Spanned<Raw>>>(text, crate::reader_options())?
            .map(Node::of),
    )
}

/// A text's characters and where each line of it starts, so an offset is a
/// line.
pub(crate) struct Lines {
    chars: Vec<char>,
    starts: Vec<u64>,
}

impl Lines {
    pub fn of(text: &str) -> Lines {
        let chars: Vec<char> = text.chars().collect();
        let mut starts = vec![0];
        for (at, ch) in chars.iter().enumerate() {
            if *ch == '\n' {
                starts.push(at as u64 + 1);
            }
        }
        Lines { chars, starts }
    }

    /// The 1-based line the character at `offset` is on.
    pub fn line_of(&self, offset: u64) -> u32 {
        let at = self.starts.partition_point(|start| *start <= offset);
        u32::try_from(at.max(1)).unwrap_or(u32::MAX)
    }

    /// The 1-based line and column (in characters) of the character at
    /// `offset`.
    pub fn position(&self, offset: u64) -> (u32, u32) {
        let line = self.line_of(offset);
        let start = self.starts.get(line as usize - 1).copied().unwrap_or(0);
        (line, u32::try_from(offset - start + 1).unwrap_or(u32::MAX))
    }

    /// The 1-based column, in UTF-16 code units (an LSP position's
    /// character, plus one), of the 1-based column `column` of `line`
    /// counted in characters.
    pub fn utf16_column(&self, line: u32, column: u32) -> u32 {
        let start = self.starts.get(line as usize - 1).copied().unwrap_or(0) as usize;
        let before = (column as usize).saturating_sub(1);
        let units: usize = self
            .chars
            .iter()
            .skip(start)
            .take(before)
            .map(|c| c.len_utf16())
            .sum();
        u32::try_from(units + 1 + before.saturating_sub(self.chars.len().saturating_sub(start)))
            .unwrap_or(u32::MAX)
    }

    /// The characters `from..to`, white space at their end left off, and
    /// where they end: the end offset.
    pub fn trimmed(&self, from: u64, to: u64) -> (String, u64) {
        let len = self.chars.len();
        let from = usize::try_from(from).unwrap_or(len).min(len);
        let mut end = usize::try_from(to).unwrap_or(len).min(len);
        while end > from && self.chars[end - 1].is_whitespace() {
            end -= 1;
        }
        (self.chars[from..end].iter().collect(), end as u64)
    }

    /// The line of the last character before `end` that is not white
    /// space: where text that runs to `end` really stops, whatever line
    /// breaks and indentation the reader counts into it.
    pub fn last_line_before(&self, end: u64) -> u32 {
        let mut at = usize::try_from(end)
            .unwrap_or(usize::MAX)
            .min(self.chars.len());
        while at > 0 && self.chars[at - 1].is_whitespace() {
            at -= 1;
        }
        self.line_of(at.saturating_sub(1) as u64)
    }
}

#[cfg(test)]
#[path = "marked.test.rs"]
mod tests;
