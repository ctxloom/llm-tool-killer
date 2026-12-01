//! Arithmetic as mvdan's expander evaluates it, over tokens the converter
//! lexes (convert's `arith`).

use super::{atoi, check, eval, Failure};
use crate::convert::{Converter, Dialect};
use crate::syntax::{Part, Word};

/// `text` lexed as the converter lexes it, then evaluated, each operand a
/// literal read by `atoi` (names are zero).
fn value(text: &str) -> Result<i64, Failure> {
    let arith = Converter::new(Dialect::Bash)
        .arith_for_test(text)
        .expect("lexes");
    let mut operand = |w: &Word| -> Result<i64, Failure> {
        let mut s = String::new();
        for p in w {
            if let Part::Lit(t) = p {
                s.push_str(t);
            }
        }
        Ok(atoi(&s))
    };
    eval(&arith, &mut operand)
}

#[test]
fn test_atoi_reads_bashs_integer_spellings() {
    for (s, n) in [
        ("0", 0),
        ("42", 42),
        (" 7 ", 7),
        ("+5", 5),
        ("-5", -5),
        ("0x1f", 31),
        ("0X1F", 31),
        ("010", 8),
        ("2#101", 5),
        ("16#ff", 255),
        ("36#z", 35),
        ("64#_", 63),
        ("64#@", 62),
        ("37#A", 36),
        ("", 0),
        ("abc", 0),
        ("1#1", 0),
        ("65#1", 0),
        ("x#1", 0),
        ("37#!", 0),
        ("37#Z", 0),
        ("9999999999999999999", i64::MAX),
        ("-9999999999999999999", -i64::MAX),
        ("08", 0),
    ] {
        assert_eq!(atoi(s), n, "{s:?}");
    }
}

#[test]
fn test_operators_and_their_precedence() {
    for (e, n) in [
        ("", 0),
        ("1 + 2 * 3", 7),
        ("(1 + 2) * 3", 9),
        ("7 / 2", 3),
        ("-7 / 2", -3),
        ("7 % 3", 1),
        ("2 ** 10", 1024),
        ("2 ** 3 ** 2", 512),
        ("1 - 2 - 3", -4),
        ("1 << 4", 16),
        ("256 >> 4", 16),
        ("1 << 64", 0),
        ("-1 >> 64", -1),
        ("1 >> 64", 0),
        ("3 < 4", 1),
        ("4 < 3", 0),
        ("3 > 4", 0),
        ("3 <= 3", 1),
        ("4 >= 5", 0),
        ("3 == 3", 1),
        ("3 != 3", 0),
        ("6 & 3", 2),
        ("6 | 3", 7),
        ("6 ^ 3", 5),
        ("1 && 0", 0),
        ("2 && 3", 1),
        ("0 || 0", 0),
        ("0 || 5", 1),
        ("!0", 1),
        ("!5", 0),
        ("~0", -1),
        ("-(3)", -3),
        ("+3", 3),
        ("1 ? 2 : 3", 2),
        ("0 ? 2 : 3", 3),
        ("1, 2", 2),
        ("1 + 2 == 3 && 4 > 3 || 0", 1),
        ("9223372036854775807 + 1", i64::MIN),
    ] {
        assert_eq!(value(e), Ok(n), "{e:?}");
    }
}

#[test]
fn test_what_go_cannot_evaluate_fails() {
    for e in [
        "1 / 0", "1 % 0", "2 ** -1", "x = 1", "x += 1", "x++", "++x", "--x", "x--",
    ] {
        assert_eq!(value(e), Err(Failure::Eval), "{e:?}");
    }
}

/// The side `&&`, `||` or `?:` skips is not evaluated, so it fails
/// nothing.
#[test]
fn test_short_circuits_skip_their_operand() {
    for e in [
        "0 && 1 / 0",
        "1 || 1 / 0",
        "1 ? 2 : 1 / 0",
        "0 ? 1 / 0 : 3",
        "0 && (x = 1)",
    ] {
        assert!(value(e).is_ok(), "{e:?}");
    }
    assert_eq!(value("0 && 1 / 0"), Ok(0));
    assert_eq!(value("1 || 1 / 0"), Ok(1));
}

#[test]
fn test_malformed_expressions_do_not_parse() {
    for e in [
        "1 +", "(1", "1 )", "1 2", "1 ? 2", ") 1", "(1) = 2", "1 $ 2",
    ] {
        let arith = Converter::new(Dialect::Bash).arith_for_test(e);
        assert!(arith.is_err(), "{e:?}");
    }
    // An assignment parses (and fails only when evaluated).
    assert!(check(
        &Converter::new(Dialect::Bash)
            .arith_for_test("1 = 2")
            .expect("lexes")
    )
    .is_ok());
    assert_eq!(value("1 = 2"), Err(Failure::Eval));
}

/// Nesting past the limit is refused, not recursed on.
#[test]
fn test_nesting_past_the_limit_does_not_parse() {
    let at = format!(
        "{}1{}",
        "(".repeat(crate::NESTING_LIMIT - 1),
        ")".repeat(crate::NESTING_LIMIT - 1)
    );
    assert!(Converter::new(Dialect::Bash).arith_for_test(&at).is_ok());
    for deep in [
        format!(
            "{}1{}",
            "(".repeat(crate::NESTING_LIMIT + 1),
            ")".repeat(crate::NESTING_LIMIT + 1)
        ),
        format!("{}1", "- ".repeat(crate::NESTING_LIMIT + 1)),
        format!("2{}", " ** 2".repeat(crate::NESTING_LIMIT + 1)),
        format!("1{}", " ? 1 : 1".repeat(crate::NESTING_LIMIT + 1)),
    ] {
        assert!(Converter::new(Dialect::Bash).arith_for_test(&deep).is_err());
    }
}
