//! A pattern matches ONE argv element: an RE2 expression implicitly
//! anchored as `^(?:p)$`, compiled once. RE2 is the language a config is
//! written in (Go ltk's regexp); this crate's engine is regex's, which is
//! linear-time like RE2 but reads a different surface syntax, so the
//! pattern is first read as RE2 reads it and written for regex:
//!
//! - **ASCII Perl classes and boundaries:** `\d`, `\w`, `\s` and `\b` are
//!   ASCII in RE2 (and `\s` has no `\v`), Unicode in regex.
//! - **What RE2 has and regex does not:** `\Q...\E` (a literal), octal
//!   `\101`, `\p{^L}`, a `{` that starts no repetition (a literal), a
//!   surrogate `\x{D800}` (matches nothing).
//! - **What regex has and RE2 does not, refused:** `A` and
//!   `\U00000041`, nested repetition (`a**`, `a{2}{3}`), counts over 1000,
//!   the flags `u`, `x` and `R`, `\<` and `\>` (RE2's are the literal
//!   characters), class set operations (`&&`, `--`, `~~`, a nested `[`).
//!
//! An option is refused in `match.command` past the program by Go's
//! best-effort check: every string the pattern matches starts with `-`, as
//! RE2's literal prefix of the compiled one-pass program says (none for a
//! program that is not one-pass, so `(-a|-b)`, whose capture comes first,
//! passes, and `-a|-b`, factored to `-[ab]`, does not).

use std::fmt;

/// A compiled pattern.
#[derive(Clone)]
pub struct Pattern {
    source: String,
}

/// Why a pattern does not compile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    /// Longer than [`crate::MAX_PATTERN_LEN`] bytes.
    TooLong,
    /// Not RE2 that regex can run: the engine's (or the translation's)
    /// account of why.
    Invalid {
        detail: String,
    },
}

impl Pattern {
    /// `source` compiled, anchored to a whole element.
    pub fn compile(source: &str) -> Result<Pattern, PatternError> {
        let _ = source;
        todo!("command-rules: a pattern compiled as RE2 reads it")
    }

    /// The pattern as written.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Whether `element` matches the whole pattern.
    pub fn is_match(&self, element: &str) -> bool {
        let _ = element;
        todo!("command-rules: a pattern matched")
    }

    /// Whether every string the pattern matches starts with `-` by Go's
    /// check (an option, not an operand); a lone `-` is an operand.
    pub fn leads_with_option(&self) -> bool {
        todo!("command-rules: Go's literal-prefix check")
    }
}

impl PartialEq for Pattern {
    fn eq(&self, other: &Pattern) -> bool {
        self.source == other.source
    }
}

impl Eq for Pattern {}

impl fmt::Debug for Pattern {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pattern({:?})", self.source)
    }
}

#[cfg(test)]
#[path = "pattern.test.rs"]
mod tests;
