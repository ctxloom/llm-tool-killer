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
//! - **What regex has and RE2 does not, refused:** `\u0041` and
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

use regex::Regex;

mod prefix;
mod translate;

/// A compiled pattern.
#[derive(Clone)]
pub struct Pattern {
    source: String,
    regex: Regex,
    leading: Leading,
}

/// What Go's check makes of a pattern's first character.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Leading {
    /// Every match starts with `-`: an option.
    Option,
    /// Not so, or not that Go's check can tell.
    Operand,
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
        if source.is_empty() {
            return Err(PatternError::Empty);
        }
        if source.len() > crate::MAX_PATTERN_LEN {
            return Err(PatternError::TooLong);
        }
        let invalid = |detail: String| PatternError::Invalid { detail };
        let translated = translate::translate(source).map_err(invalid)?;
        let regex = Regex::new(&format!("^(?:{translated})$")).map_err(|e| invalid(engine(&e)))?;
        let leading = match prefix::leads_with_option(&translated) {
            true => Leading::Option,
            false => Leading::Operand,
        };
        Ok(Pattern {
            source: source.to_string(),
            regex,
            leading,
        })
    }

    /// The pattern as written.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Whether `element` matches the whole pattern.
    pub fn is_match(&self, element: &str) -> bool {
        self.regex.is_match(element)
    }

    /// Whether every string the pattern matches starts with `-` by Go's
    /// check (an option, not an operand); a lone `-` is an operand.
    pub fn leads_with_option(&self) -> bool {
        self.leading == Leading::Option
    }
}

/// The engine's account of a pattern it refused: its last line, which
/// says why (the lines above it point into the pattern).
fn engine(error: &regex::Error) -> String {
    let text = error.to_string();
    let last = text.lines().map(str::trim).rfind(|l| !l.is_empty());
    last.unwrap_or(&text)
        .trim_start_matches("error: ")
        .to_string()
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
