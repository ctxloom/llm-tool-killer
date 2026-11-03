//! A path rule's glob checked as doublestar v4's ValidatePattern checks it
//! (the version Go ltk 0.7 links): `\` escapes the next byte, a class
//! `[...]` (`^` or `!` negating) is closed and not empty, and every `{`
//! has its `}`. Matching comes with S2.

/// Whether `pattern` is a glob doublestar would match with.
pub fn valid_glob(pattern: &str) -> bool {
    let _ = pattern;
    todo!("command-rules: doublestar's ValidatePattern")
}

#[cfg(test)]
#[path = "glob.test.rs"]
mod tests;
