//! Brace expansion as mvdan's (syntax.SplitBraces, expand.BracesSeq): the
//! braces are found in a word's unquoted literal parts and expand around
//! whatever else the word holds, quoted parts and substitutions included
//! (L3: `{"git",push,--force}` is three words, as in Go). More than 16Ki
//! words is an error, as in Go; so is a brace nesting deeper than
//! [`NESTING_LIMIT`] or words whose literal text passes [`VALUE_LIMIT`],
//! which the port adds so no expansion runs away.

use crate::expand::Fail;
use crate::syntax::{Part, Word};
use crate::{NESTING_LIMIT, VALUE_LIMIT};

/// mvdan's limit on the words one brace expansion makes.
const LIMIT: usize = 16 << 10;

#[derive(Clone, Debug)]
enum Seg {
    Part(Part),
    Brace(Brace),
}

#[derive(Clone, Debug, Default)]
struct Brace {
    sequence: bool,
    elems: Vec<Vec<Seg>>,
}

/// The words `word`'s braces expand to, or `None` when it has none.
pub(crate) fn expand(word: &Word) -> Result<Option<Vec<Word>>, Fail> {
    if !word
        .iter()
        .any(|p| matches!(p, Part::Lit(s) if s.contains('{')))
    {
        return Ok(None);
    }
    let segs = split(word)?;
    let mut size = 0;
    expand_segs(&segs, 0, &mut size).map(Some)
}

fn lit(s: &str) -> Seg {
    Seg::Part(Part::Lit(s.to_string()))
}

/// The literal text of an element, when it is all literal (mvdan's
/// Word.Lit), else "".
fn elem_lit(elem: &[Seg]) -> String {
    let mut out = String::new();
    for seg in elem {
        match seg {
            Seg::Part(Part::Lit(s)) => out.push_str(s),
            _ => return String::new(),
        }
    }
    out
}

/// mvdan's SplitBraces: the word's parts with each brace expression
/// found.
fn split(word: &Word) -> Result<Vec<Seg>, Fail> {
    let mut splitter = Splitter::default();
    for wp in word {
        match wp {
            Part::Lit(value) => splitter.lit(value)?,
            other => splitter.acc().push(Seg::Part(other.clone())),
        }
    }
    Ok(splitter.finish())
}

/// SplitBraces' state: the word so far and the braces still open, the
/// innermost last.
#[derive(Default)]
struct Splitter {
    top: Vec<Seg>,
    open: Vec<Brace>,
}

impl Splitter {
    /// Where text goes: the innermost open brace's last element, or the
    /// word.
    fn acc(&mut self) -> &mut Vec<Seg> {
        match self.open.last_mut() {
            Some(brace) => brace.elems.last_mut().expect("a brace has an element"),
            None => &mut self.top,
        }
    }

    /// One literal part, its braces, commas and `..` found (a backslash
    /// escapes the byte after it).
    fn lit(&mut self, value: &str) -> Result<(), Fail> {
        let bytes = value.as_bytes();
        let mut last = 0;
        let mut j = 0;
        while j < bytes.len() {
            let special = match bytes[j] {
                b'\\' => {
                    j += 2;
                    continue;
                }
                b'{' => {
                    self.text(&value[last..j]);
                    if self.open.len() >= NESTING_LIMIT {
                        return Err(Fail);
                    }
                    self.open.push(Brace {
                        sequence: false,
                        elems: vec![Vec::new()],
                    });
                    true
                }
                b',' if !self.open.is_empty() => {
                    self.text(&value[last..j]);
                    self.comma();
                    true
                }
                b'.' if bytes.get(j + 1) == Some(&b'.') && self.dots_may_follow() => {
                    self.text(&value[last..j]);
                    let cur = self.open.last_mut().expect("an open brace");
                    cur.sequence = true;
                    cur.elems.push(Vec::new());
                    j += 1;
                    true
                }
                b'}' if !self.open.is_empty() => {
                    self.text(&value[last..j]);
                    let br = self.open.pop().expect("an open brace");
                    close(br, self.acc());
                    true
                }
                _ => false,
            };
            if special {
                last = j + 1;
            }
            j += 1;
        }
        let rest = &value[last.min(value.len())..];
        if !rest.is_empty() || last == 0 {
            self.acc().push(lit(rest));
        }
        Ok(())
    }

    fn text(&mut self, text: &str) {
        if !text.is_empty() {
            self.acc().push(lit(text));
        }
    }

    /// A comma in the innermost brace: a new element; in a sequence, the
    /// sequence becomes a list, its `..` literal.
    fn comma(&mut self) {
        let cur = self.open.last_mut().expect("an open brace");
        if cur.sequence {
            let mut merged = std::mem::take(&mut cur.elems[0]);
            for elem in cur.elems.drain(1..) {
                merged.push(lit(".."));
                merged.extend(elem);
            }
            cur.sequence = false;
            cur.elems = vec![merged];
        }
        cur.elems.push(Vec::new());
    }

    /// Whether `..` here is a sequence's: inside a brace that is not
    /// already a list.
    fn dots_may_follow(&self) -> bool {
        self.open
            .last()
            .is_some_and(|cur| cur.sequence || cur.elems.len() == 1)
    }

    /// The word, braces never closed made literal again.
    fn finish(mut self) -> Vec<Seg> {
        while let Some(br) = self.open.pop() {
            let into = self.acc();
            into.push(lit("{"));
            for (i, elem) in br.elems.into_iter().enumerate() {
                if i > 0 {
                    into.push(lit(if br.sequence { ".." } else { "," }));
                }
                into.extend(elem);
            }
        }
        self.top
    }
}

/// A brace just closed, into the word it is in: an expression, or its
/// text when it is none (`{x}`, a broken sequence).
fn close(br: Brace, into: &mut Vec<Seg>) {
    if br.elems.len() == 1 {
        into.push(lit("{"));
        into.extend(br.elems.into_iter().flatten());
        into.push(lit("}"));
        return;
    }
    if !br.sequence {
        into.push(Seg::Brace(br));
        return;
    }
    let mut chars = [false; 2];
    let mut broken = false;
    for (i, elem) in br.elems.iter().take(2).enumerate() {
        let val = elem_lit(elem);
        if val.parse::<i64>().is_ok() {
        } else if val.len() == 1 && val.as_bytes()[0].is_ascii_alphabetic() {
            chars[i] = true;
        } else {
            broken = true;
        }
    }
    match br.elems.len() {
        3 => broken |= elem_lit(&br.elems[2]).parse::<i64>().is_err(),
        n if n > 3 => broken = true,
        _ => {}
    }
    broken |= chars[0] != chars[1];
    if !broken {
        into.push(Seg::Brace(br));
        return;
    }
    into.push(lit("{"));
    for (i, elem) in br.elems.into_iter().enumerate() {
        if i > 0 {
            into.push(lit(".."));
        }
        into.extend(elem);
    }
    into.push(lit("}"));
}

/// The words `segs` expand to, in mvdan's order (the first brace's
/// elements outermost).
fn expand_segs(segs: &[Seg], depth: usize, size: &mut usize) -> Result<Vec<Word>, Fail> {
    if depth > NESTING_LIMIT {
        return Err(Fail);
    }
    let mut words: Vec<Word> = vec![Vec::new()];
    for seg in segs {
        match seg {
            Seg::Part(p) => {
                for w in &mut words {
                    w.push(p.clone());
                }
            }
            Seg::Brace(br) => {
                let alts = expand_brace(br, depth, size)?;
                if words.len().saturating_mul(alts.len()) > LIMIT {
                    return Err(Fail);
                }
                let mut next = Vec::with_capacity(words.len() * alts.len());
                for w in &words {
                    for a in &alts {
                        let mut joined = w.clone();
                        joined.extend(a.iter().cloned());
                        next.push(joined);
                    }
                }
                words = next;
            }
        }
    }
    *size = size.saturating_add(words.iter().flatten().map(part_len).sum::<usize>());
    if *size > VALUE_LIMIT {
        return Err(Fail);
    }
    Ok(words)
}

fn part_len(p: &Part) -> usize {
    match p {
        Part::Lit(s) => s.len(),
        _ => 1,
    }
}

fn expand_brace(br: &Brace, depth: usize, size: &mut usize) -> Result<Vec<Word>, Fail> {
    if !br.sequence {
        let mut out = Vec::new();
        for elem in &br.elems {
            out.extend(expand_segs(elem, depth + 1, size)?);
            if out.len() > LIMIT {
                return Err(Fail);
            }
        }
        return Ok(out);
    }
    let (from_lit, to_lit) = (elem_lit(&br.elems[0]), elem_lit(&br.elems[1]));
    let byte = |s: &str| i64::from(s.as_bytes().first().copied().unwrap_or(0));
    let (chars, from, to) = match (from_lit.parse::<i64>(), to_lit.parse::<i64>()) {
        (Ok(f), Ok(t)) => (false, f, t),
        _ => (true, byte(&from_lit), byte(&to_lit)),
    };
    let leading_zeros = |s: &str| {
        let s = s.trim_start_matches('-');
        s.len() > 1 && s.starts_with('0')
    };
    let width = if !chars && (leading_zeros(&from_lit) || leading_zeros(&to_lit)) {
        from_lit.len().max(to_lit.len())
    } else {
        0
    };
    let upward = from <= to;
    let mut incr: i64 = 1;
    if br.elems.len() > 2 {
        let n = elem_lit(&br.elems[2])
            .parse::<i64>()
            .unwrap_or(0)
            .unsigned_abs();
        if n != 0 {
            incr = i64::try_from(n).unwrap_or(i64::MAX);
        }
    }
    let span = from.abs_diff(to) / incr.unsigned_abs();
    if span >= LIMIT as u64 {
        return Err(Fail);
    }
    let mut out = Vec::new();
    let mut n = from;
    loop {
        if (upward && n > to) || (!upward && n < to) {
            break;
        }
        let text = if chars {
            u32::try_from(n)
                .ok()
                .and_then(char::from_u32)
                .map_or_else(String::new, String::from)
        } else if width > 0 {
            // Go's %0*d: the sign inside the width.
            format!("{n:0width$}")
        } else {
            n.to_string()
        };
        out.push(vec![Part::Lit(text)]);
        n = if upward {
            n.saturating_add(incr)
        } else {
            n.saturating_sub(incr)
        };
        if (upward && n == i64::MAX) || (!upward && n == i64::MIN) {
            break;
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "braces.test.rs"]
mod tests;
