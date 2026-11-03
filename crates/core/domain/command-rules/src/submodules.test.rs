//! `@submodules` expanded, Go's tests ported (path_test.go,
//! silentnoop_test.go), then every expansion Go recorded of
//! fixtures/matcher.json's submodule sets (fixtures/go/submodules.jsonl).

use super::SubmodulesError;
use crate::testing::valid;
use crate::{Config, Decision};

fn rule(patterns: &[&str]) -> Config {
    let quoted: Vec<String> = patterns.iter().map(|p| go_text::quote(p)).collect();
    valid(&format!(
        "path_rules:\n  - id: no-submodule-edits\n    match: {{ path: [{}] }}\n    message: submodules are pinned\n",
        quoted.join(", ")
    ))
}

fn paths(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| p.to_string()).collect()
}

/// Go's words for a refusal.
fn english(error: &SubmodulesError) -> String {
    angzarr_presentation::Catalog::en_us(&[crate::EN_US])
        .expect("the catalog")
        .message(error)
}

fn denied(config: &Config, path: &str) -> bool {
    config.evaluate_path(path) != Decision::Allow
}

#[test]
fn test_the_sentinel_becomes_a_subtree_per_submodule() {
    let mut config = rule(&[".gitmodules", "@submodules"]);
    config
        .expand_submodules(&paths(&["libs/foo", "third_party/bar/"]))
        .expect("valid submodule paths expand");
    assert_eq!(
        config.path_rules[0].path,
        [".gitmodules", "libs/foo/", "third_party/bar/"]
    );
    for path in [
        "libs/foo/x.c",
        "/abs/third_party/bar/deep/y.h",
        "/p/.gitmodules",
    ] {
        assert!(denied(&config, path), "{path}");
    }
    for path in ["libs/other/x.c", "third_party/x"] {
        assert!(!denied(&config, path), "{path}");
    }
}

#[test]
fn test_with_no_submodules_the_sentinel_is_dropped() {
    let mut config = rule(&["@submodules"]);
    config.expand_submodules(&[]).expect("nothing to expand");
    assert!(config.path_rules[0].path.is_empty());
    assert!(!denied(&config, "anything/at/all.go"));
}

#[test]
fn test_a_submodule_path_that_is_no_glob_is_refused() {
    let mut config = rule(&["@submodules"]);
    let before = config.clone();
    let refused = config.expand_submodules(&paths(&["libs/foo", "weird[/dir"]));
    assert_eq!(
        refused,
        Err(SubmodulesError {
            pattern: "weird[/dir/".to_string()
        })
    );
    // Go's words, naming the path.
    assert_eq!(
        english(&refused.expect_err("refused")),
        r#"expand @submodules: invalid glob: "weird[/dir/""#
    );
    // Nothing was expanded.
    assert_eq!(config, before);
}

#[test]
fn test_every_rule_with_the_sentinel_is_expanded() {
    let mut config = valid(
        "path_rules:\n  - id: a\n    match: { path: [\"@submodules\", x] }\n    message: m\n  - id: b\n    match: { path: [y] }\n    message: m\n  - id: c\n    match: { path: [\"@submodules\"] }\n    message: m\n",
    );
    config.expand_submodules(&paths(&["s"])).expect("expanded");
    let expanded: Vec<&Vec<String>> = config.path_rules.iter().map(|r| &r.path).collect();
    assert_eq!(
        expanded,
        [&paths(&["s/", "x"]), &paths(&["y"]), &paths(&["s/"])]
    );
}

#[derive(serde::Deserialize)]
struct GoExpansion {
    submodules: Vec<String>,
    #[serde(default)]
    path: Option<Vec<String>>,
    #[serde(default)]
    error: Option<String>,
}

#[test]
fn test_every_expansion_is_gos() {
    let mut seen = 0;
    for line in include_str!("../fixtures/go/submodules.jsonl").lines() {
        let go: GoExpansion = serde_json::from_str(line).expect("a recorded expansion");
        let mut config = rule(&[".gitmodules", "@submodules", "x/"]);
        let rust = config.expand_submodules(&go.submodules);
        match (rust, &go.path, &go.error) {
            (Ok(()), Some(path), None) => {
                assert_eq!(&config.path_rules[0].path, path, "{:?}", go.submodules)
            }
            (Err(error), None, Some(message)) => {
                assert_eq!(&english(&error), message, "{:?}", go.submodules)
            }
            (rust, path, error) => {
                panic!("{:?}: Rust {rust:?}, Go {path:?} {error:?}", go.submodules)
            }
        }
        seen += 1;
    }
    assert!(seen >= 10, "{seen} expansions");
}
