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
//! The matcher is a transliteration of doublestar's (Copyright (c) 2014
//! Bob Matcuk, MIT licence), held to it by a differential over Go's own
//! verdicts (fixtures/go/globs.jsonl).

/// A glob doublestar refuses (its ErrBadPattern), found while matching.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "S2 red: the matcher calls it once implemented")]
pub(crate) struct BadGlob;

/// Whether `name` matches the whole of `pattern`, as doublestar's Match
/// says: a pattern found malformed on the way is [`BadGlob`] (a pattern
/// malformed past where matching stopped may still answer).
#[allow(dead_code, reason = "S2 red: the matcher calls it once implemented")]
pub(crate) fn glob_match(pattern: &str, name: &str) -> Result<bool, BadGlob> {
    let _ = (pattern, name);
    unimplemented!("S2 red")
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
