//! The counts made before brush runs over-state, never under-state, what
//! it will recurse on.

use super::{expansions, structural_depth};

fn depth(src: &str) -> usize {
    structural_depth(&brush_parser::tokenize_str(src).expect("tokenizes"))
}

#[test]
fn test_every_expansion_opener_is_counted_wherever_it_is() {
    assert_eq!(expansions("echo hi"), 0);
    assert_eq!(expansions("echo $x $1"), 0);
    assert_eq!(expansions("echo $(a) ${b} $((1)) $[2]"), 4);
    assert_eq!(expansions("echo '$(a)' \"${b}\" \\$(c)"), 3);
    assert_eq!(expansions("$($($(x)))"), 3);
}

#[test]
fn test_compound_commands_nest() {
    assert_eq!(depth("git push"), 0);
    assert_eq!(depth("( a )"), 1);
    assert_eq!(depth("( a ); ( b )"), 1);
    assert_eq!(depth("( ( a ) )"), 2);
    assert_eq!(depth("{ { a; }; }"), 2);
    assert_eq!(depth("if a; then if b; then c; fi; fi"), 2);
    assert_eq!(depth("if a; then b; fi; if c; then d; fi"), 1);
    assert_eq!(depth("while a; do for i in x; do b; done; done"), 2);
    assert_eq!(depth("case x in a) b;; esac; case y in c) d;; esac"), 1);
    assert_eq!(depth("[[ ( a ) ]]; [[ b ]]"), 2);
    assert_eq!(depth("until a; do b; done; select x in y; do z; done"), 1);
    assert_eq!(depth("diff <(a) >(b)"), 1);
}

/// A closer is believed only where it can close: `}` and the reserved
/// closers after a separator, the operator `)` against a `(`, never a
/// quoted or argument one.
#[test]
fn test_a_closer_that_cannot_close_is_not_believed() {
    // `}` as an argument does not close a group.
    assert_eq!(depth("{ echo }; { echo }; { a; }"), 3);
    // A quoted `)` is part of a word.
    assert_eq!(depth("( echo ')' ( echo ')' ( a ) ) )"), 3);
    // A case pattern's `)` closes no subshell (a count of every `)`
    // would make this 1).
    assert_eq!(depth("( case x in a) b;; c) d;; esac; ( e ) )"), 2);
    // `fi` as an argument closes nothing.
    assert_eq!(depth("if a; then echo fi; if b; then c; fi; fi"), 2);
    // A closer of another kind closes nothing.
    assert_eq!(depth("( a; } ; ( b ) )"), 2);
    // `done`, `esac` and `]]` close only their own.
    assert_eq!(depth("if a; then done; fi; ( b )"), 1);
    assert_eq!(depth("( esac; ( c ) )"), 2);
    assert_eq!(depth("( ]] ( d ) )"), 2);
}

/// Each separator lets a reserved closer follow it.
#[test]
fn test_every_separator_lets_a_closer_follow() {
    for sep in [";", "&", "\n"] {
        assert_eq!(depth(&format!("{{ a{sep} }}; ( b )")), 1, "{sep:?}");
    }
    // After `&&`, `||`, `|` or `;;` a `}` would be a command's word.
    for sep in ["&&", "||", "|", ";;"] {
        assert_eq!(depth(&format!("{{ a {sep} }}; ( b )")), 2, "{sep:?}");
    }
}
