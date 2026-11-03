//! A path rule's glob checked as doublestar v4's ValidatePattern checks it
//! (the version Go ltk 0.7 links): `\` escapes the next byte, a class
//! `[...]` (`^` or `!` negating) is closed and not empty, and every `{`
//! has its `}`. Matching comes with S2.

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
