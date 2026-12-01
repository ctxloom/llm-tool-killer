//! Arithmetic, as mvdan's expander evaluates it (expand/arith.go): Go's
//! 64-bit wrapping integers, its operators and their precedence, each
//! operand a word expanded and then read as a number or, recursively, as
//! a variable's name. The environment is read-only to the lowering, so an
//! assignment (`x=1`, `x++`) fails, as it does in Go, and the word takes
//! the literal fallback. `&&`, `||` and `?:` leave the operand they skip
//! unexpanded, so its substitutions are not captured, as in Go.

use crate::syntax::{Arith, ArithTok, Word};
use crate::NESTING_LIMIT;

/// Every operator, longest first, so the lexer takes the longest.
pub(crate) const OPERATORS: [&str; 39] = [
    "<<=", ">>=", "**", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "++", "--", "+=", "-=",
    "*=", "/=", "%=", "&=", "^=", "|=", "+", "-", "*", "/", "%", "<", ">", "=", "!", "~", "&", "^",
    "|", "?", ":", ",", "(", ")",
];

/// Why an arithmetic expression has no value: the word it is in takes the
/// literal fallback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// It does not parse.
    Syntax(String),
    /// It parses, and cannot be evaluated: a division by zero, an
    /// assignment, or an operand that failed to expand.
    Eval,
}

/// Whether `arith` parses (no operand is expanded).
pub(crate) fn check(arith: &Arith) -> Result<(), String> {
    let mut never = |_: &Word| Ok(0);
    let mut p = Parser {
        toks: &arith.0,
        at: 0,
        depth: 0,
        operand: &mut never,
    };
    match p.whole(false) {
        Ok(_) => Ok(()),
        Err(Failure::Syntax(why)) => Err(why),
        Err(Failure::Eval) => Ok(()),
    }
}

/// The value of `arith`, each operand's word valued by `operand`.
pub(crate) fn eval(
    arith: &Arith,
    operand: &mut dyn FnMut(&Word) -> Result<i64, Failure>,
) -> Result<i64, Failure> {
    let mut p = Parser {
        toks: &arith.0,
        at: 0,
        depth: 0,
        operand,
    };
    p.whole(true)
}

/// mvdan's `atoi`: bash's integer spellings (a sign, `0x`, a leading `0`
/// for octal, `base#digits`), anything else zero.
pub(crate) fn atoi(s: &str) -> i64 {
    let s = s.trim();
    let (neg, s) = if let Some(rest) = s.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = s.strip_prefix('-') {
        (true, rest)
    } else {
        (false, s)
    };
    let (base, digits) = if let Some(rest) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        (16, rest)
    } else if let Some(rest) = s.strip_prefix('0') {
        (8, rest)
    } else if let Some((base, digits)) = s.split_once('#') {
        match base.parse::<i64>() {
            Ok(b) if (2..=64).contains(&b) => (b, digits),
            _ => return 0,
        }
    } else {
        (10, s)
    };
    let n = if base > 36 {
        large_base(digits, base)
    } else {
        // Go's strconv.ParseInt: an empty or bad string is 0, an
        // out-of-range one the nearest bound.
        let radix = u32::try_from(base).unwrap_or(10);
        match i64::from_str_radix(digits, radix) {
            Ok(n) => n,
            Err(e) => match e.kind() {
                std::num::IntErrorKind::PosOverflow => i64::MAX,
                std::num::IntErrorKind::NegOverflow => i64::MIN,
                _ => 0,
            },
        }
    };
    if neg {
        n.wrapping_neg()
    } else {
        n
    }
}

/// Bases 37 to 64, in bash's digits: 0-9, a-z, A-Z, `@`, `_`.
fn large_base(s: &str, base: i64) -> i64 {
    let mut n: i64 = 0;
    for c in s.bytes() {
        let d = match c {
            b'0'..=b'9' => i64::from(c - b'0'),
            b'a'..=b'z' => i64::from(c - b'a') + 10,
            b'A'..=b'Z' => i64::from(c - b'A') + 36,
            b'@' => 62,
            b'_' => 63,
            _ => return 0,
        };
        if d >= base {
            return 0;
        }
        n = n.wrapping_mul(base).wrapping_add(d);
    }
    n
}

struct Parser<'a, 'o> {
    toks: &'a [ArithTok],
    at: usize,
    depth: usize,
    operand: &'o mut dyn FnMut(&Word) -> Result<i64, Failure>,
}

/// Binary operators by precedence, lowest first (bash's, as mvdan's
/// parser has them); assignments, `?:` and `**` are handled apart.
const LEVELS: [&[&str]; 10] = [
    &["||"],
    &["&&"],
    &["|"],
    &["^"],
    &["&"],
    &["==", "!="],
    &["<", ">", "<=", ">="],
    &["<<", ">>"],
    &["+", "-"],
    &["*", "/", "%"],
];

const ASSIGNMENTS: [&str; 11] = [
    "=", "+=", "-=", "*=", "/=", "%=", "<<=", ">>=", "&=", "^=", "|=",
];

fn syntax(why: &str) -> Failure {
    Failure::Syntax(why.to_string())
}

impl Parser<'_, '_> {
    fn peek_op(&self) -> Option<&'static str> {
        match self.toks.get(self.at) {
            Some(ArithTok::Op(op)) => Some(op),
            _ => None,
        }
    }

    fn eat(&mut self, op: &str) -> bool {
        if self.peek_op() == Some(op) {
            self.at += 1;
            return true;
        }
        false
    }

    /// The whole expression; empty is zero.
    fn whole(&mut self, live: bool) -> Result<i64, Failure> {
        if self.toks.is_empty() {
            return Ok(0);
        }
        let v = self.comma(live)?;
        if self.at < self.toks.len() {
            return Err(syntax("unexpected arithmetic token"));
        }
        Ok(v)
    }

    fn comma(&mut self, live: bool) -> Result<i64, Failure> {
        let mut v = self.assignment(live)?;
        while self.eat(",") {
            v = self.assignment(live)?;
        }
        Ok(v)
    }

    fn assignment(&mut self, live: bool) -> Result<i64, Failure> {
        let start = self.at;
        let v = self.ternary(live)?;
        if let Some(op) = self.peek_op().filter(|op| ASSIGNMENTS.contains(op)) {
            // Only a name can be assigned to.
            if self.at != start + 1 || !matches!(self.toks.get(start), Some(ArithTok::Operand(_))) {
                return Err(syntax("invalid arithmetic assignment"));
            }
            let _ = op;
            self.at += 1;
            self.descend()?;
            let v = self.assignment(live);
            self.depth -= 1;
            v?;
            // The environment is read-only: Go's envSet fails.
            return if live { Err(Failure::Eval) } else { Ok(0) };
        }
        Ok(v)
    }

    fn ternary(&mut self, live: bool) -> Result<i64, Failure> {
        let cond = self.binary(0, live)?;
        if !self.eat("?") {
            return Ok(cond);
        }
        self.descend()?;
        let yes = self.assignment(live && cond != 0);
        let no = yes.and_then(|yes| {
            if !self.eat(":") {
                return Err(syntax("ternary operator missing : after ?"));
            }
            Ok((yes, self.assignment(live && cond == 0)?))
        });
        self.depth -= 1;
        let (yes, no) = no?;
        Ok(if cond != 0 { yes } else { no })
    }

    fn binary(&mut self, level: usize, live: bool) -> Result<i64, Failure> {
        let Some(ops) = LEVELS.get(level) else {
            return self.power(live);
        };
        let mut x = self.binary(level + 1, live)?;
        while let Some(op) = self.peek_op().filter(|op| ops.contains(op)) {
            self.at += 1;
            // `&&` and `||` leave the right side unevaluated when the left
            // decides.
            let right_live = match op {
                "&&" => live && x != 0,
                "||" => live && x == 0,
                _ => live,
            };
            let y = self.binary(level + 1, right_live)?;
            x = match op {
                "&&" => i64::from(x != 0 && y != 0),
                "||" => i64::from(x != 0 || y != 0),
                _ if !live => 0,
                _ => apply(op, x, y)?,
            };
        }
        Ok(x)
    }

    fn power(&mut self, live: bool) -> Result<i64, Failure> {
        let x = self.unary(live)?;
        if !self.eat("**") {
            return Ok(x);
        }
        self.descend()?;
        let y = self.power(live);
        self.depth -= 1;
        let y = y?;
        if !live {
            return Ok(0);
        }
        apply("**", x, y)
    }

    fn unary(&mut self, live: bool) -> Result<i64, Failure> {
        let Some(op) = self
            .peek_op()
            .filter(|op| matches!(*op, "!" | "~" | "+" | "-" | "++" | "--"))
        else {
            return self.postfix(live);
        };
        self.at += 1;
        self.descend()?;
        let v = self.unary(live);
        self.depth -= 1;
        let v = v?;
        Ok(match op {
            "!" => i64::from(v == 0),
            "~" => !v,
            "-" => v.wrapping_neg(),
            "+" => v,
            // `++x`: an assignment.
            _ if live => return Err(Failure::Eval),
            _ => 0,
        })
    }

    fn postfix(&mut self, live: bool) -> Result<i64, Failure> {
        let v = self.primary(live)?;
        if self.peek_op().is_some_and(|op| op == "++" || op == "--") {
            self.at += 1;
            if live {
                return Err(Failure::Eval);
            }
        }
        Ok(v)
    }

    fn descend(&mut self) -> Result<(), Failure> {
        self.depth += 1;
        if self.depth > NESTING_LIMIT {
            return Err(syntax("arithmetic nested too deeply"));
        }
        Ok(())
    }

    fn primary(&mut self, live: bool) -> Result<i64, Failure> {
        match self.toks.get(self.at) {
            Some(ArithTok::Operand(word)) => {
                self.at += 1;
                if live {
                    (self.operand)(word)
                } else {
                    Ok(0)
                }
            }
            Some(ArithTok::Op("(")) => {
                self.at += 1;
                self.descend()?;
                let v = self.comma(live);
                self.depth -= 1;
                let v = v?;
                if !self.eat(")") {
                    return Err(syntax("reached ) without matching ("));
                }
                Ok(v)
            }
            Some(ArithTok::Op(op)) => Err(Failure::Syntax(format!(
                "not a valid arithmetic operator: {op}"
            ))),
            None => Err(syntax("arithmetic expression ends early")),
        }
    }
}

/// One binary operator, as Go's binArit computes it.
fn apply(op: &str, x: i64, y: i64) -> Result<i64, Failure> {
    // A shift past the width is Go's: all bits out.
    let shift = |y: i64| u32::try_from(y).ok().filter(|s| *s < 64);
    Ok(match op {
        "+" => x.wrapping_add(y),
        "-" => x.wrapping_sub(y),
        "*" => x.wrapping_mul(y),
        "/" if y == 0 => return Err(Failure::Eval),
        "/" => x.wrapping_div(y),
        "%" if y == 0 => return Err(Failure::Eval),
        "%" => x.wrapping_rem(y),
        "**" if y < 0 => return Err(Failure::Eval),
        "**" => {
            let (mut p, mut a, mut b) = (1i64, x, y);
            while b > 0 {
                if b & 1 != 0 {
                    p = p.wrapping_mul(a);
                }
                b >>= 1;
                a = a.wrapping_mul(a);
            }
            p
        }
        "==" => i64::from(x == y),
        "!=" => i64::from(x != y),
        "<" => i64::from(x < y),
        ">" => i64::from(x > y),
        "<=" => i64::from(x <= y),
        ">=" => i64::from(x >= y),
        "&" => x & y,
        "|" => x | y,
        "^" => x ^ y,
        "<<" => shift(y).map_or(0, |s| x << s),
        ">>" => shift(y).map_or(if x < 0 { -1 } else { 0 }, |s| x >> s),
        _ => return Err(syntax("unsupported binary arithmetic operator")),
    })
}

#[cfg(test)]
#[path = "arith.test.rs"]
mod tests;
