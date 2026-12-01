//! What is counted before brush is let near a command line, so no depth of
//! nesting can exhaust the stack it is parsed on (mitigation 2: a stack
//! overflow aborts, and an abort is a fail-open the host reads as allow).
//!
//! brush recurses in three places:
//! - its tokenizer, once for each `$(`, `$((`, `$[` or `${` inside
//!   another: bounded by [`expansions`], a count of every one of them in
//!   the text, side by side or nested, before the tokenizer runs;
//! - its parser, once for each compound command inside another: bounded
//!   by [`structural_depth`], measured on the tokens, before the parser
//!   runs;
//! - the converter's own re-reading of each substitution's body, whose
//!   depth it counts itself.
//!
//! Each count can only over-state what brush will do: an opener is always
//! counted, and a closer only undoes the opener it certainly closes.

use brush_parser::Token;

/// How many expansions (`$(`, `$((`, `$[`, `${`) `src` holds, wherever
/// they are: quoted, escaped or nested, each is counted.
pub(crate) fn expansions(src: &str) -> usize {
    let bytes = src.as_bytes();
    bytes
        .windows(2)
        .filter(|w| w[0] == b'$' && matches!(w[1], b'(' | b'[' | b'{'))
        .count()
}

/// What a structural opener is closed by.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Opener {
    /// `(`, an operator: closed by the `)` operator.
    Paren,
    /// `{`: closed by a `}` that ends a list.
    Brace,
    /// `if`: closed by `fi`.
    If,
    /// `case`: closed by `esac`.
    Case,
    /// `for`, `while`, `until`, `select`: closed by `done`.
    Loop,
    /// `[[`: closed by `]]`.
    Test,
}

/// The deepest nesting of compound commands the tokens hold: an opener
/// pushes, and a closer pops only the opener on top that it closes, and
/// only where it can close one (a reserved word after a separator).
pub(crate) fn structural_depth(tokens: &[Token]) -> usize {
    let mut stack: Vec<Opener> = Vec::new();
    let mut deepest = 0;
    // Whether the token before ends a list, so a reserved closer may
    // follow it.
    let mut after_separator = true;
    // Whether the token before ends a case item, so `esac` may follow.
    let mut after_item = false;
    for token in tokens {
        let (text, operator) = match token {
            Token::Operator(t, _) => (t.as_str(), true),
            Token::Word(t, _) => (t.as_str(), false),
        };
        let pushed = if operator {
            text.ends_with('(').then_some(Opener::Paren)
        } else {
            match text {
                "{" => Some(Opener::Brace),
                "if" => Some(Opener::If),
                "case" => Some(Opener::Case),
                "for" | "while" | "until" | "select" => Some(Opener::Loop),
                "[[" => Some(Opener::Test),
                _ => None,
            }
        };
        if let Some(opener) = pushed {
            stack.push(opener);
            deepest = deepest.max(stack.len());
        } else {
            let closes = if operator {
                (text == ")").then_some(Opener::Paren)
            } else if after_separator {
                match text {
                    "}" => Some(Opener::Brace),
                    "fi" => Some(Opener::If),
                    "esac" => Some(Opener::Case),
                    "done" => Some(Opener::Loop),
                    _ => None,
                }
            } else if after_item && text == "esac" {
                Some(Opener::Case)
            } else {
                (text == "]]").then_some(Opener::Test)
            };
            if closes.is_some() && stack.last().copied() == closes {
                stack.pop();
            }
        }
        // Only a list's end: after `&&`, `|` or `;;` a `}` would be a
        // command's word, not a closer.
        after_separator = operator && matches!(text, ";" | "&" | "\n");
        after_item = operator && matches!(text, ";;" | ";&" | ";;&");
    }
    deepest
}

#[cfg(test)]
#[path = "scan.test.rs"]
mod tests;
