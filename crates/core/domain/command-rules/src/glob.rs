//! A path rule's glob, checked ([`valid_glob`]) and matched
//! ([`glob_match`]) as doublestar v4.10.3 (the version Go ltk 0.7 links)
//! checks and matches it, `/` the separator:
//!
//! - `*` any run of non-separators; `?` one non-separator character;
//! - `**` any number of whole path segments, as a segment of its own
//!   (`/**/`, a leading `**/` or a trailing `/**`), else a `*` (bash's
//!   globstar);
//! - `[...]` a class, `^` or `!` negating, with `a-z` ranges; it must be
//!   closed and not empty;
//! - `{a,b}` alternatives, nested ones too;
//! - `\` escapes the next character.
//!
//! The matcher is a transliteration of doublestar's match.go, held to it
//! by a differential over Go's own verdicts (fixtures/go/globs.jsonl).
//! doublestar's licence, which a substantial portion carries:
//!
//! > The MIT License (MIT)
//! >
//! > Copyright (c) 2014 Bob Matcuk
//! >
//! > Permission is hereby granted, free of charge, to any person obtaining
//! > a copy of this software and associated documentation files (the
//! > "Software"), to deal in the Software without restriction, including
//! > without limitation the rights to use, copy, modify, merge, publish,
//! > distribute, sublicense, and/or sell copies of the Software, and to
//! > permit persons to whom the Software is furnished to do so, subject to
//! > the following conditions:
//! >
//! > The above copyright notice and this permission notice shall be
//! > included in all copies or substantial portions of the Software.
//! >
//! > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
//! > EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
//! > MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
//! > IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
//! > CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
//! > TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
//! > SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

/// A glob doublestar refuses (its ErrBadPattern), found while matching.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct BadGlob;

/// Whether `name` matches the whole of `pattern`, as doublestar's Match
/// says: a pattern found malformed on the way is [`BadGlob`] (a pattern
/// malformed past where matching stopped may still answer).
pub(crate) fn glob_match(pattern: &str, name: &str) -> Result<bool, BadGlob> {
    Matching {
        pattern,
        name,
        doublestar: None,
        star: None,
    }
    .run(0, 0)
}

/// Where a `*` or a `**/` was met: the pattern just past it, and the name
/// where its match so far ends. A mismatch backtracks to the latest one.
#[derive(Copy, Clone)]
struct Backtrack {
    pattern: usize,
    name: usize,
}

/// One match in progress (doublestar's doMatchWithSeparator, its
/// separator `/`, validating, case-sensitive), byte offsets into both.
#[derive(Clone)]
struct Matching<'a> {
    pattern: &'a str,
    name: &'a str,
    doublestar: Option<Backtrack>,
    star: Option<Backtrack>,
}

/// What one step of the pattern does with the name.
enum Step {
    /// Matched; the loop goes on.
    On,
    /// No match here: backtrack, or fail.
    Miss,
    /// Decided.
    Done(Result<bool, BadGlob>),
}

impl Matching<'_> {
    fn run(mut self, mut at: usize, mut name_at: usize) -> Result<bool, BadGlob> {
        let mut segment_start = true;
        let (pattern, name) = (self.pattern.as_bytes(), self.name);
        while name_at < name.len() {
            let step = match pattern.get(at) {
                Some(b'*') => self.star(&mut at, name_at, &mut segment_start),
                Some(b'?') => {
                    segment_start = false;
                    let (c, len) = decode(name, name_at);
                    match c == '/' {
                        true => Step::Miss,
                        false => {
                            at += 1;
                            name_at += len;
                            Step::On
                        }
                    }
                }
                Some(b'[') => {
                    segment_start = false;
                    self.class(&mut at, &mut name_at)
                }
                Some(b'{') => {
                    return self.alternatives(at, name_at);
                }
                Some(_) => self.literal(&mut at, &mut name_at, &mut segment_start),
                None => Step::Miss,
            };
            match step {
                Step::On => continue,
                Step::Done(result) => return result,
                Step::Miss => {}
            }
            if let Some(star) = self.star.as_mut() {
                // A `*` takes one more character, never the separator.
                let (c, len) = decode(name, star.name);
                if c != '/' {
                    star.name += len;
                    at = star.pattern;
                    name_at = star.name;
                    segment_start = false;
                    continue;
                }
            }
            if let Some(doublestar) = self.doublestar.as_mut() {
                // A `**/` takes one more segment.
                if let Some(slash) = name[doublestar.name..].find('/') {
                    name_at = doublestar.name + slash + 1;
                    doublestar.name = name_at;
                    at = doublestar.pattern;
                    segment_start = true;
                    continue;
                }
            }
            // What is left of the pattern (nothing is valid).
            if !valid_glob(&self.pattern[at..]) {
                return Err(BadGlob);
            }
            return Ok(false);
        }
        // The name is spent: a match if the rest of the pattern can match
        // nothing.
        zero_length(&self.pattern[at..])
    }

    /// A `*`, or a `**` that stands as a whole segment.
    fn star(&mut self, at: &mut usize, name_at: usize, segment_start: &mut bool) -> Step {
        let pattern = self.pattern.as_bytes();
        *at += 1;
        if pattern.get(*at) == Some(&b'*') {
            *at += 1;
            if *segment_start {
                if *at >= pattern.len() {
                    // A trailing `/**`: the rest of the name, whatever it is.
                    return Step::Done(Ok(true));
                }
                if pattern[*at] == b'/' {
                    *at += 1;
                    self.doublestar = Some(Backtrack {
                        pattern: *at,
                        name: name_at,
                    });
                    self.star = None;
                    return Step::On;
                }
            }
        }
        *segment_start = false;
        self.star = Some(Backtrack {
            pattern: *at,
            name: name_at,
        });
        Step::On
    }

    /// A class `[...]` against the name's next character.
    fn class(&self, at: &mut usize, name_at: &mut usize) -> Step {
        let pattern = self.pattern.as_bytes();
        *at += 1;
        if *at >= pattern.len() {
            return Step::Done(Err(BadGlob));
        }
        let (c, c_len) = decode(self.name, *name_at);
        let negate = matches!(pattern[*at], b'!' | b'^');
        if negate {
            *at += 1;
        }
        if *at >= pattern.len() || pattern[*at] == b']' {
            return Step::Done(Err(BadGlob));
        }
        let mut matched = false;
        // The character before a `-`, if it can start a range.
        let mut last: Option<char> = None;
        while *at < pattern.len() && pattern[*at] != b']' {
            let (mut p, len) = decode(self.pattern, *at);
            *at += len;
            if let Some(low) = last {
                if p == '-' && *at < pattern.len() && pattern[*at] != b']' {
                    if pattern[*at] == b'\\' {
                        *at += 1;
                    }
                    let (high, len) = decode(self.pattern, *at);
                    *at += len;
                    if low <= c && c <= high {
                        matched = true;
                        break;
                    }
                    last = None;
                    continue;
                }
            }
            if p == '\\' {
                let (escaped, len) = decode(self.pattern, *at);
                p = escaped;
                *at += len;
            }
            if p == c {
                matched = true;
                break;
            }
            // doublestar's sentinel for "no range start" is the last code
            // point, so that one never starts a range.
            last = (p != char::MAX).then_some(p);
        }
        if matched == negate {
            if *at >= pattern.len() {
                return Step::Done(Err(BadGlob));
            }
            return Step::Miss;
        }
        let Some(close) = index_unescaped(&pattern[*at..], b']') else {
            return Step::Done(Err(BadGlob));
        };
        *at += close + 1;
        *name_at += c_len;
        Step::On
    }

    /// `{a,b}`: each alternative in turn, written in place of the braces,
    /// matched from here with the backtracks as they stand.
    fn alternatives(&self, at: usize, name_at: usize) -> Result<bool, BadGlob> {
        let pattern = self.pattern;
        let open = at + 1;
        let Some(close) = index_closing_alternative(&pattern.as_bytes()[open..]) else {
            return Err(BadGlob);
        };
        let close = open + close;
        let mut from = open;
        loop {
            let comma = index_next_alternative(&pattern.as_bytes()[from..close]).map(|i| from + i);
            let end = comma.unwrap_or(close);
            let written = format!(
                "{}{}{}",
                &pattern[..at],
                &pattern[from..end],
                &pattern[close + 1..]
            );
            let attempt = Matching {
                pattern: &written,
                ..self.clone()
            }
            .run(at, name_at);
            match comma {
                Some(comma) => {
                    if attempt != Ok(false) {
                        return attempt;
                    }
                    from = comma + 1;
                }
                None => return attempt,
            }
        }
    }

    /// Any other character, `\\` escaping it, against the name's next.
    fn literal(&self, at: &mut usize, name_at: &mut usize, segment_start: &mut bool) -> Step {
        let pattern = self.pattern.as_bytes();
        if pattern[*at] == b'\\' {
            *at += 1;
            if *at >= pattern.len() {
                return Step::Done(Err(BadGlob));
            }
        }
        let (p, p_len) = decode(self.pattern, *at);
        let (c, c_len) = decode(self.name, *name_at);
        if p != c {
            // Back to a backslash just before, to backtrack or validate
            // from: doublestar looks at the byte before, escaping or
            // escaped.
            if *at > 0 && pattern[*at - 1] == b'\\' {
                *at -= 1;
            }
            return Step::Miss;
        }
        *at += p_len;
        *name_at += c_len;
        *segment_start = p == '/';
        Step::On
    }
}

/// Whether what is left of a pattern matches the empty string
/// (doublestar's isZeroLengthPattern): nothing, `*`, `**`, `/**`, `**/`,
/// `/**/`, or alternatives one of which does; else the rest is validated.
fn zero_length(pattern: &str) -> Result<bool, BadGlob> {
    if matches!(pattern, "" | "*" | "**" | "/**" | "**/" | "/**/") {
        return Ok(true);
    }
    let bytes = pattern.as_bytes();
    if bytes[0] == b'{' {
        let Some(close) = index_closing_alternative(&bytes[1..]) else {
            return Err(BadGlob);
        };
        let close = close + 1;
        let mut from = 1;
        loop {
            let comma = index_next_alternative(&bytes[from..close]).map(|i| from + i);
            let end = comma.unwrap_or(close);
            let attempt = zero_length(&format!("{}{}", &pattern[from..end], &pattern[close + 1..]));
            match comma {
                Some(comma) => {
                    if attempt != Ok(false) {
                        return attempt;
                    }
                    from = comma + 1;
                }
                None => return attempt,
            }
        }
    }
    match valid_glob(pattern) {
        true => Ok(false),
        false => Err(BadGlob),
    }
}

/// The character at byte `at` of `s` and its length; past the end, the
/// replacement character and no length (Go's utf8.DecodeRuneInString of
/// an empty string).
fn decode(s: &str, at: usize) -> (char, usize) {
    s.get(at..)
        .and_then(|rest| rest.chars().next())
        .map_or(('\u{fffd}', 0), |c| (c, c.len_utf8()))
}

/// The first `byte` not escaped by a `\\` (indexUnescapedByte).
fn index_unescaped(s: &[u8], byte: u8) -> Option<usize> {
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'\\' {
            i += 1;
        } else if s[i] == byte {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The `}` closing the alternatives whose `{` is just before `s`, past
/// nested ones, escapes and classes (indexMatchedClosingAlt).
fn index_closing_alternative(s: &[u8]) -> Option<usize> {
    let mut depth: i64 = 1;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 1,
            b'[' => i = skip_class(s, i),
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// The `,` ending the first alternative of `s`, the inside of a `{...}`,
/// past nested ones, escapes and classes (indexNextAlt).
fn index_next_alternative(s: &[u8]) -> Option<usize> {
    let mut depth: i64 = 1;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 1,
            b'[' => i = skip_class(s, i),
            b'{' => depth += 1,
            b'}' => depth -= 1,
            b',' if depth == 1 => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

/// From a `[` at `open`, the index of its `]` (escapes skipped), or the
/// end of `s` when it does not close.
fn skip_class(s: &[u8], open: usize) -> usize {
    // From the `[` itself, which is neither an escape nor the close.
    let mut i = open;
    while i < s.len() {
        match s[i] {
            b'\\' => i += 1,
            b']' => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// Whether `pattern` is a glob doublestar would match with.
pub fn valid_glob(pattern: &str) -> bool {
    let bytes = pattern.as_bytes();
    let mut alternatives = 0usize;
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            // The next byte is escaped: there must be one.
            b'\\' => {
                if bytes.get(at + 1).is_none() {
                    return false;
                }
                at += 2;
            }
            // On to the class's `]`, which outside a class is a plain
            // byte.
            b'[' => match class_end(bytes, at + 1) {
                Some(end) => at = end,
                None => return false,
            },
            b'{' => {
                alternatives += 1;
                at += 1;
            }
            b'}' => {
                let Some(open) = alternatives.checked_sub(1) else {
                    return false;
                };
                alternatives = open;
                at += 1;
            }
            _ => at += 1,
        }
    }
    alternatives == 0
}

/// The index of the `]` closing the class whose content starts at
/// `start`, if it closes and is not empty.
fn class_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start;
    if matches!(bytes.get(at), Some(b'^' | b'!')) {
        at += 1;
    }
    if matches!(bytes.get(at), None | Some(b']')) {
        return None;
    }
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 2,
            b']' => return Some(at),
            _ => at += 1,
        }
    }
    None
}

#[cfg(test)]
#[path = "glob.test.rs"]
mod tests;
