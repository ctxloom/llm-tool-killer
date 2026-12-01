//! The expander, checked through the frontend over the fixture
//! environment: the corner cases the corpus parity test does not reach.

use crate::testing::{argvs, bash, lower_in, Env};

fn argv(src: &str) -> Vec<String> {
    argvs(&bash(src)).last().cloned().unwrap_or_default()
}

fn last_in(env: Env, src: &str) -> Vec<String> {
    argvs(&lower_in(env, src).expect("parses"))
        .last()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn test_parameter_operators() {
    for (src, want) in [
        (
            "x=abc; echo ${x:-d} ${y:-d} ${x-d} ${y-d}",
            vec!["echo", "abc", "d", "abc", "d"],
        ),
        (
            "x=abc; echo ${x:+d} ${y:+d} ${x+d} ${y+d}",
            vec!["echo", "d", "d"],
        ),
        ("x=abc; echo ${x:=d} ${x=d}", vec!["echo", "abc", "abc"]),
        ("x=abc; echo ${x:?no} ${x?no}", vec!["echo", "abc", "abc"]),
        ("x=abc; echo ${#x} ${#y}", vec!["echo", "3", "0"]),
        (
            "x=abcdef; echo ${x:1:2} ${x:4} ${x: -2} ${x:1:-1} ${x:10}",
            vec!["echo", "bc", "ef", "ef", "bcde"],
        ),
        (
            "x=aXbX; echo ${x/X/y} ${x//X/y} ${x/Z/y} ${x//X}",
            vec!["echo", "aybX", "ayby", "aXbX", "ab"],
        ),
        (
            "x=abc; echo ${x^} ${x^^} ${x^^[ab]}",
            vec!["echo", "Abc", "ABC", "ABc"],
        ),
        ("x=ABC; echo ${x,} ${x,,}", vec!["echo", "aBC", "abc"]),
        (
            "x=abc; echo ${x@U} ${x@u} ${x@L} ${x@Q} ${x@a} ${x@P} ${x@A}",
            vec!["echo", "ABC", "Abc", "abc", "abc", "abc", "x=abc"],
        ),
        ("x='a b'; echo ${x@Q}", vec!["echo", "'a", "b'"]),
        ("y=x; x=git; echo ${!y}", vec!["echo", "git"]),
        (
            "x=a.b.c; echo ${x%.*} ${x%%.*} ${x#*.} ${x##*.}",
            vec!["echo", "a.b", "a", "b.c", "c"],
        ),
    ] {
        assert_eq!(argv(src), want, "{src:?}");
    }
}

#[test]
fn test_failed_expansions_take_the_literal_fallback() {
    for (src, want) in [
        ("git ${y:?gone} push", vec!["git", "push"]),
        ("git ${y?gone} push", vec!["git", "push"]),
        ("git ${y:=v} push", vec!["git", "push"]),
        ("git ${y=v} push", vec!["git", "push"]),
        ("git $((1/0)) push", vec!["git", "push"]),
        ("git ${!y} push", vec!["git", "push"]),
    ] {
        assert_eq!(argv(src), want, "{src:?}");
    }
}

#[test]
fn test_quoting_and_splitting() {
    for (src, want) in [
        ("x='a  b'; echo $x \"$x\"", vec!["echo", "a", "b", "a  b"]),
        ("echo '' \"\" x", vec!["echo", "", "", "x"]),
        (
            "echo $'a\\tb' $'\\x41\\101\\u00e9\\n' $'\\q'",
            vec!["echo", "a\tb", "AA\u{e9}\n", "\\q"],
        ),
        ("echo $'a\\0b'", vec!["echo", "a"]),
        ("echo \"a\\\"b\\$c\\\\d\\e\"", vec!["echo", "a\"b$c\\d\\e"]),
        ("echo a\\ b", vec!["echo", "a b"]),
        ("x=*; echo \"$x\" $x", vec!["echo", "*", "*"]),
        ("echo \"$@\" \"$*\" $@ $*", vec!["echo", "", ""]),
        ("echo \"${@:1}\" \"${@#x}\"", vec!["echo"]),
        ("echo $((2+3)) \"$((2*3))\"", vec!["echo", "5", "6"]),
        ("x=3; echo $((x*2)) $((y+1))", vec!["echo", "6", "1"]),
        ("a=b; b=4; echo $((a+1))", vec!["echo", "5"]),
    ] {
        assert_eq!(argv(src), want, "{src:?}");
    }
}

#[test]
fn test_a_custom_ifs_from_the_environment() {
    let env = Env::fixture().with("IFS", ":").with("P", "git:push");
    assert_eq!(last_in(env, "$P"), ["git", "push"]);
    // An empty IFS is unset, as Go's environment reads it.
    let env = Env::fixture().with("IFS", "").with("P", "git push");
    assert_eq!(last_in(env, "$P"), ["git", "push"]);
}

#[test]
fn test_array_elements() {
    for (src, want) in [
        (
            "a=(x y z); echo ${a[1]} ${a[-1]} ${a[5]} ${#a[*]}",
            vec!["echo", "y", "z", "3"],
        ),
        (
            "a=(x y z); echo ${a[@]:1} ${a[@]:1:1} ${a[@]: -1}",
            vec!["echo", "y", "z", "y", "z"],
        ),
        ("a=(x y z); echo \"${a[*]}\"", vec!["echo", "x y z"]),
        (
            "a=(x y z); echo \"${a[@]/y/Y}\" \"${a[@]#x}\"",
            vec!["echo", "x", "Y", "z", "", "y", "z"],
        ),
        ("a=(x y z); echo ${!a[@]}", vec!["echo", "0", "1", "2"]),
        (
            "a=([2]=x [5]=y); echo ${a[@]} ${!a[@]} ${a[@]:3}",
            vec!["echo", "x", "y", "2", "5", "y"],
        ),
        ("a=(x y); a[1]=Y; echo ${a[@]}", vec!["echo", "x", "Y"]),
        ("a=x; echo ${a[0]} ${a[1]} ${a[@]}", vec!["echo", "x", "x"]),
        ("a=(x y); a=(z); echo ${a[@]}", vec!["echo", "z"]),
        ("declare -A m=([k]=v); echo ${m[k]}", vec!["echo"]),
    ] {
        assert_eq!(argv(src), want, "{src:?}");
    }
}

#[test]
fn test_brace_expansion_with_other_parts() {
    assert_eq!(argv("x=b; echo a{$x,c}"), ["echo", "ab", "ac"]);
    assert_eq!(argv("echo {a,b}$((1+1))"), ["echo", "a2", "b2"]);
}
