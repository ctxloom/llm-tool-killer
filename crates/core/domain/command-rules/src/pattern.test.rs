//! Patterns held to Go's: every pattern of the corpus (command-rules'
//! fixtures/patterns.json, and every pattern of the config cases Go
//! accepts) compiles iff Go's regexp compiles it, matches the same
//! elements of the generated element set, and takes Go's option check,
//! as scripts/go-ltk-fixtures.sh recorded them from Go ltk's own code
//! (fixtures/go/patterns.jsonl), but for what the workspace's
//! fixtures/divergences.yaml lists under `patterns`.

use super::{Pattern, PatternError};

#[derive(serde::Deserialize)]
struct Corpus {
    elements: Vec<String>,
}

#[derive(serde::Deserialize)]
struct GoVerdict {
    pattern: String,
    #[serde(default)]
    refused: Option<serde_json::Value>,
    #[serde(default)]
    leads_with_option: bool,
    #[serde(default)]
    matches: Vec<usize>,
}

fn elements() -> Vec<String> {
    let corpus: Corpus =
        serde_json::from_str(include_str!("../fixtures/patterns.json")).expect("the corpus");
    corpus.elements
}

fn go_verdicts() -> Vec<GoVerdict> {
    include_str!("../fixtures/go/patterns.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded verdict"))
        .collect()
}

/// The patterns fixtures/divergences.yaml lists, with the id of the
/// divergence listing each.
fn divergent() -> Vec<(String, String)> {
    let doc = serde_saphyr::from_str::<serde_json::Value>(include_str!(
        "../../../../../fixtures/divergences.yaml"
    ))
    .expect("fixtures/divergences.yaml parses");
    let mut listed = Vec::new();
    for entry in doc
        .get("divergences")
        .and_then(|v| v.as_array().map(Vec::as_slice))
        .unwrap_or_default()
    {
        let id = entry.get("id").and_then(serde_json::Value::as_str);
        for pattern in entry
            .get("patterns")
            .and_then(|v| v.as_array().map(Vec::as_slice))
            .unwrap_or_default()
        {
            let pattern = pattern.as_str().expect("a pattern");
            listed.push((pattern.to_string(), id.unwrap_or_default().to_string()));
        }
    }
    listed
}

/// What the pattern does here, in the shape Go's verdict has.
fn verdict(source: &str, elements: &[String]) -> (bool, bool, Vec<usize>) {
    match Pattern::compile(source) {
        Err(_) => (false, false, Vec::new()),
        Ok(pattern) => {
            let matched = (0..elements.len())
                .filter(|&i| pattern.is_match(&elements[i]))
                .collect();
            (true, pattern.leads_with_option(), matched)
        }
    }
}

// Every recorded pattern compiles, matches and is option-checked as Go's,
// but the listed divergences.
#[test]
fn test_every_pattern_reads_as_gos_but_the_divergences() {
    let elements = elements();
    let verdicts = go_verdicts();
    let divergent = divergent();
    assert!(verdicts.len() > 200, "the recorded patterns are there");
    let mut mismatched = Vec::new();
    for go in &verdicts {
        let expected = (
            go.refused.is_none(),
            go.leads_with_option,
            go.matches.clone(),
        );
        let ours = verdict(&go.pattern, &elements);
        let listed = divergent.iter().any(|(p, _)| p == &go.pattern);
        if (ours == expected) == listed {
            mismatched.push(format!(
                "{:?}: Go {expected:?}, ours {ours:?}, listed {listed}",
                go.pattern
            ));
        }
    }
    assert!(mismatched.is_empty(), "{}", mismatched.join("\n"));
}

// `\d` is ASCII, as RE2's: no other script's digits.
#[test]
fn test_perl_classes_are_ascii() {
    let digit = Pattern::compile(r"\d+").unwrap();
    assert!(digit.is_match("42"));
    assert!(!digit.is_match("\u{663}"));
    assert!(!digit.is_match("\u{ff15}"));
    let word = Pattern::compile(r"\w+").unwrap();
    assert!(word.is_match("x_9"));
    assert!(!word.is_match("\u{e9}"));
    let space = Pattern::compile(r"\s").unwrap();
    assert!(space.is_match("\t"));
    assert!(!space.is_match("\u{b}"));
    assert!(!space.is_match("\u{a0}"));
}

// (?i) folds Unicode case, as RE2's: the Kelvin sign is a k.
#[test]
fn test_case_folding_is_unicodes() {
    let k = Pattern::compile("(?i)k").unwrap();
    for element in ["k", "K", "\u{212a}"] {
        assert!(k.is_match(element), "{element:?}");
    }
    let sharp = Pattern::compile("(?i)\u{df}").unwrap();
    assert!(sharp.is_match("\u{1e9e}"));
    assert!(!sharp.is_match("ss"));
}

// Anchored to the whole element: `a|b` is `^(?:a|b)$`, never `^a|b$`.
#[test]
fn test_a_pattern_is_anchored_to_the_whole_element() {
    let either = Pattern::compile("a|b").unwrap();
    assert!(either.is_match("a"));
    assert!(either.is_match("b"));
    assert!(!either.is_match("xb"));
    assert!(!either.is_match("ax"));
    assert_eq!(either.source(), "a|b");
}

#[test]
fn test_an_empty_or_overlong_pattern_is_refused() {
    assert_eq!(Pattern::compile(""), Err(PatternError::Empty));
    let longest = "a".repeat(crate::MAX_PATTERN_LEN);
    assert!(Pattern::compile(&longest).is_ok());
    assert_eq!(
        Pattern::compile(&format!("{longest}a")),
        Err(PatternError::TooLong)
    );
}

// What regex reads and RE2 does not is refused; what RE2 reads and regex
// does not reads as RE2 reads it.
#[test]
fn test_the_surface_syntax_is_re2s() {
    for refused in [
        r"\u0041",
        r"\U00000041",
        "a**",
        "a++",
        "a{2}{3}",
        "a{1001}",
        "(?x)a",
        "(?u)a",
        // RE2 reads `a--b` as the range a to `-`, which is backwards.
        "[a--b]",
        r"\e",
    ] {
        assert!(
            matches!(Pattern::compile(refused), Err(PatternError::Invalid { .. })),
            "{refused:?}"
        );
    }
    for (pattern, element) in [
        (r"\Q*.+\E", "*.+"),
        (r"\101", "A"),
        (r"\p{^L}", "1"),
        ("a{,2}", "a{,2}"),
        ("{", "{"),
        (r"\<", "<"),
        (r"\>", ">"),
        ("[&]", "&"),
        // regex's class operators are RE2's literal characters.
        ("[a&&b]", "&"),
        ("[a~~b]", "~"),
        ("[[a]]", "a]"),
        ("[-]", "-"),
        ("[]a]", "]"),
        ("a{1000}", &"a".repeat(1000)),
    ] {
        let compiled = Pattern::compile(pattern).unwrap_or_else(|e| panic!("{pattern:?}: {e:?}"));
        assert!(compiled.is_match(element), "{pattern:?} on {element:?}");
    }
    let surrogate = Pattern::compile(r"\x{D800}").unwrap();
    assert!(!surrogate.is_match("\u{fffd}"));
}

// Go's best-effort option check: RE2's literal prefix of a one-pass
// program, so a capture first hides the dash, factoring reveals it, and a
// lone dash is an operand.
#[test]
fn test_an_option_is_found_as_gos_literal_prefix_finds_it() {
    for (pattern, option) in [
        ("--force", true),
        ("-f", true),
        ("-", false),
        ("(-a|-b)", false),
        ("(?:-a|-b)", true),
        ("-a|-b", true),
        ("--force|-f", true),
        ("--get(-all|-regexp)?|--list|-l|--show-origin", false),
        ("-+", true),
        ("-*", false),
        ("-?", false),
        ("-{2}", true),
        ("(?i)-f", true),
        (r"\-f", true),
        ("[-]f", true),
        ("(-)f", false),
        ("-(f)", true),
        ("a-f", false),
        ("push", false),
    ] {
        let compiled = Pattern::compile(pattern).unwrap();
        assert_eq!(compiled.leads_with_option(), option, "{pattern:?}");
    }
}

// A pattern is its source: two compiled from the same text are equal, and
// it shows as that text.
#[test]
fn test_a_pattern_is_its_source() {
    let a = Pattern::compile("a+").unwrap();
    assert_eq!(a, Pattern::compile("a+").unwrap());
    assert_ne!(a, Pattern::compile("a*").unwrap());
    assert_eq!(format!("{a:?}"), "Pattern(\"a+\")");
}

// A pattern regex refuses carries regex's account of why: its last line,
// without the `error:` before it.
#[test]
fn test_a_refused_pattern_says_why_in_regexs_words() {
    assert_eq!(
        Pattern::compile("(?=a)"),
        Err(PatternError::Invalid {
            detail: "look-around, including look-ahead and look-behind, is not supported"
                .to_string()
        })
    );
}
