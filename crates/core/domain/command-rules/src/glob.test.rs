//! doublestar's ValidatePattern, case by case; its Match as its own
//! documentation has it; then both held to Go's verdicts over every
//! (glob, path) of fixtures/globs.json (fixtures/go/globs.jsonl), and each
//! glob as a path rule's pattern.

use super::{glob_match, valid_glob, BadGlob};
use crate::testing::valid;

#[test]
fn test_a_glob_is_valid_as_doublestar_validates_it() {
    for (pattern, valid) in [
        ("*.lock", true),
        ("src/**/*.go", true),
        ("{a,b}.txt", true),
        ("{a,{b,c}}", true),
        ("[!x]y", true),
        ("[^x]y", true),
        ("[]]", false),
        ("[]", false),
        ("[!]", false),
        ("[^]", false),
        ("[", false),
        ("[abc", false),
        ("[a\\]]", true),
        ("[a\\", false),
        ("a{b", false),
        ("a}", false),
        ("a\\", false),
        ("a\\*b", true),
        ("", true),
        ("vendor", true),
        // An escape skips one byte, inside a class and out.
        ("abc\\[{", false),
        ("[abc\\]x]", true),
        ("[a\\]", false),
        // A class after the first byte.
        ("a[]", false),
        ("a[b]", true),
        // What a class holds is no alternation.
        ("[{]", true),
        ("[}]", true),
    ] {
        assert_eq!(valid_glob(pattern), valid, "{pattern:?}");
    }
}

#[test]
fn test_a_glob_matches_as_doublestar_documents() {
    for (pattern, name, matched) in [
        ("*", "a", Ok(true)),
        ("*", "a/b", Ok(false)),
        ("a/*", "a/b", Ok(true)),
        ("a/**", "a/b/c", Ok(true)),
        ("a/**", "a", Ok(true)),
        ("**/c", "a/b/c", Ok(true)),
        ("**/c", "c", Ok(true)),
        ("a/**/c", "a/c", Ok(true)),
        ("a/**/c", "a/b/x/c", Ok(true)),
        // A doublestar that is not a whole segment is a star.
        ("a/**.txt", "a/b.txt", Ok(true)),
        ("a/**.txt", "a/b/c.txt", Ok(false)),
        ("?", "a", Ok(true)),
        ("?", "/", Ok(false)),
        ("?", "\u{e9}", Ok(true)),
        ("[abc]", "b", Ok(true)),
        ("[!abc]", "b", Ok(false)),
        ("[^abc]", "d", Ok(true)),
        ("[a-c]", "b", Ok(true)),
        ("[a-c]", "d", Ok(false)),
        ("{a,b}", "b", Ok(true)),
        ("{a,b}", "c", Ok(false)),
        ("x{a,{b,c}}", "xc", Ok(true)),
        ("\\*", "*", Ok(true)),
        ("\\*", "a", Ok(false)),
        ("[", "a", Err(BadGlob)),
        ("a[", "a", Err(BadGlob)),
        ("{a", "a", Err(BadGlob)),
        // Malformed past where the match failed: still found.
        ("b[", "a", Err(BadGlob)),
        // The last code point never starts a range: its `-` is itself.
        ("[\u{10ffff}-z]", "-", Ok(true)),
        ("[\u{10ffff}-z]", "m", Ok(false)),
        // A `-` at a class's end is itself.
        ("[a-", "-", Err(BadGlob)),
        // A failed escaped character is validated from its backslash.
        ("\\x{a}", "y", Ok(false)),
        ("\\\u{e9}", "y", Ok(false)),
        // A class's `]` is found past escapes.
        ("[a\\]x]", "a", Ok(true)),
        // Classes and nested alternatives inside alternatives.
        ("{[}]}", "}", Ok(true)),
        ("{{a,b},c}", "c", Ok(true)),
        ("{[a}", "a", Err(BadGlob)),
        ("{[\\]}]}", "}", Ok(true)),
        ("", "", Ok(true)),
        ("", "a", Ok(false)),
        ("a", "", Ok(false)),
    ] {
        assert_eq!(glob_match(pattern, name), matched, "{pattern:?} {name:?}");
    }
}

#[derive(serde::Deserialize)]
struct Globs {
    globs: Vec<String>,
    paths: Vec<String>,
}

#[derive(serde::Deserialize)]
struct GoGlob {
    glob: String,
    valid: bool,
    /// One character a path: m matched, - not, e malformed.
    #[serde(rename = "match")]
    matched: String,
    /// One character a path: m when a path rule of the glob catches it.
    rule: String,
}

#[test]
fn test_every_glob_verdict_is_doublestars() {
    let cases: Globs =
        serde_json::from_str(include_str!("../fixtures/globs.json")).expect("fixtures/globs.json");
    let mut differ = Vec::new();
    let mut verdicts = 0;
    let mut globs = 0;
    for line in include_str!("../fixtures/go/globs.jsonl").lines() {
        let go: GoGlob = serde_json::from_str(line).expect("a recorded glob verdict");
        assert_eq!(cases.globs[globs], go.glob);
        globs += 1;
        if valid_glob(&go.glob) != go.valid {
            differ.push(format!("{:?}: valid {}", go.glob, go.valid));
        }
        let rule = valid_glob(go.glob.trim_end_matches('/')).then(|| {
            valid(&format!(
                "path_rules:\n  - id: g\n    match: {{ path: [{}] }}\n    message: m\n",
                go_text::quote(&go.glob)
            ))
            .path_rules
            .remove(0)
        });
        for ((path, matched), caught) in cases
            .paths
            .iter()
            .zip(go.matched.chars())
            .zip(go.rule.chars())
        {
            let rust = match glob_match(&go.glob, path) {
                Ok(true) => 'm',
                Ok(false) => '-',
                Err(BadGlob) => 'e',
            };
            if rust != matched {
                differ.push(format!("{:?} {path:?}: Rust {rust}, Go {matched}", go.glob));
            }
            // A glob the config reader refuses is never a rule's.
            if let Some(rule) = &rule {
                let rust = if rule.matches_path(path) { 'm' } else { '-' };
                if rust != caught {
                    differ.push(format!(
                        "rule {:?} {path:?}: Rust {rust}, Go {caught}",
                        go.glob
                    ));
                }
            }
            verdicts += 1;
        }
    }
    assert_eq!(globs, cases.globs.len());
    assert!(verdicts > 50_000, "{verdicts} verdicts");
    assert_eq!(
        differ,
        Vec::<String>::new(),
        "{} of {verdicts} differ",
        differ.len()
    );
}
