//! Shell patterns as mvdan matches them (pattern.Regexp): translated to a
//! regular expression and matched by an engine that runs in linear time,
//! so no pattern stalls on any value (L3: the spike's backtracking matcher
//! took 9 s on 40 characters). Only what the expander uses is here: `*`,
//! `?`, bracket expressions and escapes, not filename or extended-glob
//! matching.

/// A pattern mvdan refuses (a trailing `\`, a bad range or class): the
/// operation leaves its value as it was.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Invalid;

/// `pat` as a regular expression, its stars greedy (Go's Regexp with no
/// mode).
pub(crate) fn regexp(pat: &str) -> Result<String, Invalid> {
    Ok(format!("(?s){}", tokens(pat)?.concat()))
}

/// `pat` read backwards, as a regular expression: what matches a string's
/// reverse, so a shortest suffix is found as the shortest prefix of the
/// reversed value, by the engine's earliest match and no captures.
pub(crate) fn reversed(pat: &str) -> Result<String, Invalid> {
    let mut toks = tokens(pat)?;
    toks.reverse();
    Ok(format!("(?s){}", toks.concat()))
}

/// The pattern's elements, each as a regular expression: a star, a `?`,
/// a bracket expression, or one character.
fn tokens(pat: &str) -> Result<Vec<String>, Invalid> {
    let chars: Vec<char> = pat.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        out.push(match c {
            '*' => ".*".to_string(),
            '?' => ".".to_string(),
            '\\' => {
                let Some(&next) = chars.get(i) else {
                    return Err(Invalid);
                };
                i += 1;
                regex::escape(&next.to_string())
            }
            '[' => match bracket(&chars, i)? {
                Some((class, end)) => {
                    i = end;
                    class
                }
                // An unmatched `[` is a literal, and the rest reparsed.
                None => "\\[".to_string(),
            },
            _ => regex::escape(&c.to_string()),
        });
    }
    Ok(out)
}

/// The bracket expression opening just before `start`, as a regular
/// expression class, and where it ends; `None` when it never closes.
fn bracket(chars: &[char], start: usize) -> Result<Option<(String, usize)>, Invalid> {
    let mut out = String::from("[");
    let mut i = start;
    let mut deferred = false;
    let mut class_error = false;
    let next = |i: &mut usize| {
        let c = chars.get(*i).copied();
        if c.is_some() {
            *i += 1;
        }
        c
    };
    let Some(mut c) = next(&mut i) else {
        return Ok(None);
    };
    if c == '!' || c == '^' {
        out.push('^');
        let Some(n) = next(&mut i) else {
            return Ok(None);
        };
        c = n;
    }
    if c == ']' {
        out.push_str("\\]");
        let Some(n) = next(&mut i) else {
            return Ok(None);
        };
        c = n;
    }
    loop {
        match c {
            '\\' => match next(&mut i) {
                None => {
                    return if class_error { Err(Invalid) } else { Ok(None) };
                }
                Some(e) => out.push_str(&escape_in_class(e)),
            },
            '-' => {
                out.push('-');
                let before = i.checked_sub(2).and_then(|j| chars.get(j)).copied();
                let after = chars.get(i).copied();
                if let (Some(b), Some(a)) = (before, after) {
                    if a != ']' && b > a {
                        deferred = true;
                    }
                }
            }
            ']' => {
                if deferred {
                    return Err(Invalid);
                }
                out.push(']');
                return Ok(Some((out, i)));
            }
            '[' => {
                let rest: String = chars[i..].iter().collect();
                match char_class(&rest) {
                    Ok(0) => out.push_str("\\["),
                    Ok(n) => {
                        out.push('[');
                        out.push_str(&rest[..n]);
                        i += rest[..n].chars().count();
                    }
                    Err(n) => {
                        class_error = true;
                        deferred = true;
                        out.push_str("\\[");
                        if n > 0 {
                            out.push_str(&regex::escape(&rest[..n]));
                            i += rest[..n].chars().count();
                        }
                    }
                }
            }
            other => out.push_str(&escape_in_class(other)),
        }
        match next(&mut i) {
            Some(n) => c = n,
            None => return if class_error { Err(Invalid) } else { Ok(None) },
        }
    }
}

/// A character inside a class, escaped where the engine would read it as
/// more than itself (`\`, `[`, `]`, and the set operators `&`, `~`, `-`).
fn escape_in_class(c: char) -> String {
    if matches!(c, '\\' | '[' | ']' | '&' | '~' | '-' | '^') {
        format!("\\{c}")
    } else {
        c.to_string()
    }
}

/// The length, in bytes, of the `[:name:]` element starting just after a
/// `[` in a bracket (`:alpha:]`), 0 when none starts there, or an error
/// (with the length to skip) for a malformed or unknown one.
fn char_class(s: &str) -> Result<usize, usize> {
    if s.starts_with('.') || s.starts_with('=') {
        let close = if s.starts_with('.') { ".]" } else { "=]" };
        return Err(s[1..].find(close).map_or(0, |n| n + 3));
    }
    let Some(name) = s.strip_prefix(':') else {
        return Ok(0);
    };
    let Some(end) = name.find(":]") else {
        return Err(0);
    };
    match &name[..end] {
        "alnum" | "alpha" | "ascii" | "blank" | "cntrl" | "digit" | "graph" | "lower" | "print"
        | "punct" | "space" | "upper" | "word" | "xdigit" => Ok(end + 3),
        _ => Err(end + 3),
    }
}

/// mvdan's QuoteMeta: `pat` with its pattern characters escaped, so it
/// matches only itself.
pub(crate) fn quote_meta(pat: &str) -> String {
    let mut out = String::with_capacity(pat.len());
    for c in pat.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A compiled pattern, or none when the pattern is invalid.
pub(crate) fn compile(expr: &str) -> Option<regex::Regex> {
    regex::RegexBuilder::new(expr)
        .size_limit(crate::VALUE_LIMIT * 4)
        .build()
        .ok()
}

#[cfg(test)]
#[path = "pattern.test.rs"]
mod tests;
