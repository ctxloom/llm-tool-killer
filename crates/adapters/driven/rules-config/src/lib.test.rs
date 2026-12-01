//! The rules source held to Go ltk 0.7: every config case of
//! fixtures/configs read as Go reads it (fixtures/go/configs.jsonl, from
//! Go's own rules package by scripts/go-ltk-fixtures.sh), but for what the
//! workspace's fixtures/divergences.yaml lists under `configs`; the
//! versioning rule, the removed forms and the discovery walk case by case.

use std::path::{Path, PathBuf};

use coded_diagnostic::{Arg, Diagnostic};
use command_rules::{Action, Background, Config, Mode};
use file_system::{Fs, Perms, Rooted};
use presentation::Catalog;
use serde_json::{json, Value};

use super::{discover, read, LoadError, LoadProblem, NoConfig, ReadError, SEARCHED};

/// Go's verdict on one config case.
#[derive(serde::Deserialize, Debug)]
struct GoVerdict {
    name: String,
    accepted: bool,
    #[serde(default)]
    config: Option<Value>,
    #[serde(default)]
    refusal: Option<GoRefusal>,
}

#[derive(serde::Deserialize, Debug)]
struct GoRefusal {
    kind: String,
    #[serde(default)]
    sentinel: Option<String>,
    message: String,
}

fn go_verdicts() -> Vec<GoVerdict> {
    include_str!("../fixtures/go/configs.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded verdict"))
        .collect()
}

/// The text of the config case `name`.
fn case(name: &str) -> String {
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("the crate dir");
    fs.read_to_string(&PathBuf::from(format!("fixtures/configs/{name}.yaml")))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The config cases fixtures/divergences.yaml lists.
fn divergent() -> Vec<String> {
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
        assert!(
            entry
                .get("ruling")
                .and_then(serde_json::Value::as_str)
                .is_some(),
            "every divergence names its ruling"
        );
        for name in entry
            .get("configs")
            .and_then(|v| v.as_array().map(Vec::as_slice))
            .unwrap_or_default()
        {
            listed.push(name.as_str().expect("a case name").to_string());
        }
    }
    listed
}

/// Every message a refusal here can carry.
fn catalog() -> Catalog {
    Catalog::en_us(&[super::EN_US, command_rules::EN_US]).expect("the catalog")
}

/// A config's meaning in the shape Go's harness writes it.
pub(super) fn meaning(config: &Config) -> Value {
    fn patterns(ps: &[command_rules::Pattern]) -> Vec<&str> {
        ps.iter().map(|p| p.source()).collect()
    }
    let base = |rule: &command_rules::Rule| {
        let (mode, confirm) = match rule.mode {
            Mode::Enable => ("enable", Value::Null),
            Mode::Disable => ("disable", Value::Null),
            Mode::Confirm(c) => (
                "confirm",
                json!({"window_seconds": c.window_seconds, "delay_seconds": c.delay_seconds}),
            ),
        };
        json!({
            "id": rule.id, "action": rule.action.name(), "mode": mode,
            "message": rule.message, "suggest": rule.suggest, "confirm": confirm,
        })
    };
    let with = |mut base: Value, key: &str, value: Value| {
        base[key] = value;
        base
    };
    let rules: Vec<Value> = config
        .rules
        .iter()
        .map(|r| {
            let m = &r.matching;
            let shells: Vec<&str> = m.shells.iter().map(|s| s.name()).collect();
            with(
                base(&r.rule),
                "match",
                json!({
                    "command": patterns(&m.command), "align": m.align.name(),
                    "args_any": patterns(&m.args_any), "args_all": patterns(&m.args_all),
                    "unless": patterns(&m.unless),
                    "backgrounded": m.backgrounded == Background::Required, "shells": shells,
                }),
            )
        })
        .collect();
    let path_rules: Vec<Value> = config
        .path_rules
        .iter()
        .map(|r| with(base(&r.rule), "path", json!(r.path)))
        .collect();
    let d = &config.defaults;
    json!({
        "defaults": {
            "shell": d.shell.map(|s| s.name()).unwrap_or_default(),
            "on_parse_error": d.on_parse_error.name(),
            "repeat_window_seconds": d.repeat_window_seconds,
            "repeat_delay_seconds": d.repeat_delay_seconds,
        },
        "rules": rules,
        "path_rules": path_rules,
    })
}

/// The rule language's own refusal inside a load refusal, if it is one.
fn rule_language(error: &LoadError) -> Option<&coded_diagnostic::Report> {
    match &error.problem {
        LoadProblem::Decode(report) if report.code().starts_with("command-rules-") => Some(report),
        _ => None,
    }
}

/// Where Go's verdict and ours differ on `go`, if they do.
fn difference(
    go: &GoVerdict,
    ours: &Result<Config, LoadError>,
    catalog: &Catalog,
) -> Option<String> {
    match (ours, go.accepted, &go.refusal) {
        (Ok(config), true, _) => {
            let ours = meaning(config);
            let theirs = go.config.as_ref().expect("an accepted case's meaning");
            (&ours != theirs).then(|| format!("means {ours} where Go means {theirs}"))
        }
        (Ok(_), false, Some(refusal)) => {
            Some(format!("accepted where Go refuses: {}", refusal.message))
        }
        (Err(error), true, _) => Some(format!(
            "refused where Go accepts: {}",
            catalog.message(error)
        )),
        (Err(error), false, Some(refusal))
            if matches!(refusal.kind.as_str(), "rule" | "defaults") =>
        {
            let Some(report) = rule_language(error) else {
                return Some(format!(
                    "refused as {} where Go refuses as {}",
                    error.code(),
                    refusal.message
                ));
            };
            let ours = catalog.message(report);
            let same = match refusal.sentinel.as_deref() {
                // The regex engine's account of a pattern that does not
                // compile is its own: everything around it is Go's.
                Some("invalid-pattern") if !refusal.message.contains("longer than") => {
                    let (head, _) = refusal
                        .message
                        .split_once(": error parsing regexp")
                        .expect("Go's detail");
                    let tail = refusal
                        .message
                        .rsplit_once(" (RE2")
                        .map(|(_, t)| t)
                        .expect("Go's hint");
                    ours.starts_with(&format!("{head}: "))
                        && ours.ends_with(&format!(" (RE2{tail}"))
                }
                _ => ours == refusal.message,
            };
            (!same).then(|| format!("refused as {ours:?} where Go says {:?}", refusal.message))
        }
        // Go refuses it before the rule language (its version, its YAML,
        // its decode): any refusal here is the same verdict.
        (Err(_), false, _) => None,
        (_, false, None) => panic!("{}: a refusal with no account", go.name),
    }
}

// Every config case reads as Go reads it, but the listed divergences,
// each of which does not.
#[test]
fn test_every_config_case_reads_as_gos_but_the_divergences() {
    let catalog = catalog();
    let divergent = divergent();
    let verdicts = go_verdicts();
    assert!(verdicts.len() > 150, "the recorded verdicts are there");
    let mut wrong = Vec::new();
    for go in &verdicts {
        let ours = parse(Some(&go.name), &case(&go.name));
        let difference = difference(go, &ours, &catalog);
        match (difference, divergent.contains(&go.name)) {
            (Some(difference), false) => wrong.push(format!("{}: {difference}", go.name)),
            (None, true) => wrong.push(format!(
                "{}: listed as a divergence, reads as Go's",
                go.name
            )),
            _ => {}
        }
    }
    for name in &divergent {
        assert!(
            verdicts.iter().any(|go| &go.name == name),
            "{name}: listed, not recorded"
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The config `text` holds, read through a file as every config is, its
/// refusal naming `source`.
pub(super) fn parse(source: Option<&str>, text: &str) -> Result<Config, LoadError> {
    let fs = tree(&[("/w/config.yaml", text)], &[], "/w");
    match read(&fs, &at("/w/config.yaml")) {
        Ok(config) => Ok(config),
        Err(ReadError::Refused(mut error)) => {
            error.source = source.map(str::to_string);
            Err(error)
        }
        Err(other) => panic!("not a refusal: {other}"),
    }
}

/// The code of `text`'s refusal, as the loader or the rule language says.
pub(super) fn refused(text: &str) -> String {
    let error = parse(None, text).expect_err("refused");
    rule_language(&error)
        .map(|report| report.code().to_string())
        .unwrap_or_else(|| error.problem.code().to_string())
}

// The config-versioning rule: an unstamped file, an empty one and a
// comment-only one are generation 0 (the extension's `version: 1` among
// them), and the stamps 0 to 2 are read, each migrated to generation 2;
// 3 is too new and a non-integer is refused.
#[test]
fn test_configs_are_read_to_the_versioning_rule() {
    for unstamped in [
        "",
        "# nothing\n",
        "rules: []\n",
        "defaults: {shell: bash}\n",
        "version: 1\n",
    ] {
        assert!(parse(None, unstamped).is_ok(), "{unstamped:?}");
    }
    assert_eq!(parse(None, ""), Ok(Config::empty()));
    for stamped in 0..=super::CURRENT {
        assert!(
            parse(None, &format!("schema_version: {stamped}\n")).is_ok(),
            "{stamped}"
        );
    }
    assert_eq!(refused("schema_version: 3\n"), "rules-config-too-new");
    assert_eq!(
        refused("schema_version: one\n"),
        "rules-config-version-not-an-integer"
    );
    assert_eq!(
        refused("schema_version: 2\nbogus: 1\n"),
        "rules-config-decode"
    );
    let error = parse(Some(".ltk/config.yaml"), "schema_version: 3\n").expect_err("refused");
    assert_eq!(error.kind, super::KIND);
    assert_eq!(error.source.as_deref(), Some(".ltk/config.yaml"));
}

// Each removed form is refused at its rule and field with the line that
// replaces it, before the strict decode (which would only call the key
// unknown) and before an unknown key ahead of it in the match.
#[test]
fn test_each_removed_form_names_its_replacement() {
    let rule =
        |m: &str| format!("schema_version: 2\nrules:\n  - id: a\n    message: no\n    match:\n{m}");
    for (m, code) in [
        (
            "      unless_arg_contains: ['@']\n",
            "command-rules-removed-unless-arg-contains",
        ),
        (
            "      min_operands: 2\n",
            "command-rules-removed-min-operands",
        ),
        (
            "      path: ['*.lock']\n",
            "command-rules-removed-match-path",
        ),
        (
            "      command: git\n",
            "command-rules-removed-scalar-command",
        ),
        (
            "      bogus: 1\n      min_operands: 2\n",
            "command-rules-removed-min-operands",
        ),
    ] {
        assert_eq!(refused(&rule(m)), code, "{m}");
    }
    // A path rule's `path` is no removed form, nor is a list command.
    assert!(parse(
        None,
        "schema_version: 2\npath_rules:\n  - id: p\n    message: no\n    match: {path: [x]}\n"
    )
    .is_ok());
    assert!(parse(None, &rule("      command: [git]\n")).is_ok());
    let error = parse(
        None,
        &format!(
            "{}  - match:\n      min_operands: 1\n",
            rule("      command: [git]\n")
        ),
    )
    .expect_err("refused");
    let report = rule_language(&error).expect("the rule language's refusal");
    let at = report
        .args()
        .into_iter()
        .find_map(|(name, arg)| match (name, arg) {
            ("at", Arg::Nested(at)) => Some(at.to_string()),
            _ => None,
        })
        .expect("where");
    assert_eq!(
        at,
        "command-rules-at-index list=rules index=1 field=match.min_operands"
    );
}

/// `path` (written `/w/a`) under the host's top, so a test's paths are
/// absolute on every host.
pub(super) fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

/// A temporary tree holding `files` (paths with their text) and the
/// directories `dirs`, its working directory `cwd`.
pub(super) fn tree(files: &[(&str, &str)], dirs: &[&str], cwd: &str) -> Rooted {
    let fs = Rooted::temp_with_cwd(&at(cwd)).expect("a temporary tree");
    for dir in dirs.iter().copied().chain([cwd]) {
        fs.create_dir_all(&at(dir), os::Mode::DIR)
            .expect("a directory");
    }
    for (path, text) in files {
        let path = at(path);
        if let Some(parent) = path.parent() {
            fs.create_dir_all(parent, os::Mode::DIR)
                .expect("a directory");
        }
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
    }
    fs
}

#[test]
fn test_the_nearest_config_is_found_by_the_first_name_tried() {
    assert_eq!(SEARCHED, [".ltk/config.yaml", ".ltk.yaml"]);
    let all: Vec<(&str, &str)> = SEARCHED.iter().map(|name| (*name, "")).collect();
    for first in 0..SEARCHED.len() {
        let files: Vec<(String, &str)> = all[first..]
            .iter()
            .map(|(n, t)| (format!("/w/{n}"), *t))
            .collect();
        let files: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), *t)).collect();
        let fs = tree(&files, &[], "/w");
        assert_eq!(discover(&fs), Some(at(&format!("/w/{}", SEARCHED[first]))));
    }
    let fs = tree(
        &[("/w/.ltk.yaml", ""), ("/w/a/b/.ltk/config.yaml", "")],
        &[],
        "/w/a/b",
    );
    assert_eq!(discover(&fs), Some(at("/w/a/b/.ltk/config.yaml")));
    let fs = tree(&[("/w/.ltk.yaml", "")], &["/w/a/b"], "/w/a/b");
    assert_eq!(discover(&fs), Some(at("/w/.ltk.yaml")));
}

// The names Go read before `.ltk/` (owner ruling Q11, 2026-12-01) are not
// read: a directory holding only one has no config, in the directory itself
// and from below it.
#[test]
fn test_the_retired_config_names_are_not_read() {
    for name in [
        "llm-tool-killer.yaml",
        ".llm-tool-killer.yaml",
        ".config/llm-tool-killer.yaml",
    ] {
        let file = format!("/w/{name}");
        let fs = tree(&[(file.as_str(), "")], &["/w/a"], "/w");
        assert_eq!(discover(&fs), None, "{name}");
        let fs = tree(&[(file.as_str(), "")], &["/w/a"], "/w/a");
        assert_eq!(discover(&fs), None, "{name} from below");
    }
}

// The walk stops at the first directory holding a .git directory, after
// trying it, and passes a .git file (a worktree's, a submodule's).
#[test]
fn test_the_walk_stops_at_a_git_directory_and_passes_a_gitfile() {
    let fs = tree(
        &[("/w/.ltk.yaml", "")],
        &["/w/repo/.git", "/w/repo/sub"],
        "/w/repo/sub",
    );
    assert_eq!(discover(&fs), None);
    let fs = tree(
        &[("/w/repo/.ltk.yaml", "")],
        &["/w/repo/.git", "/w/repo/sub"],
        "/w/repo/sub",
    );
    assert_eq!(discover(&fs), Some(at("/w/repo/.ltk.yaml")));
    let fs = tree(
        &[("/w/.ltk.yaml", ""), ("/w/repo/sub/.git", "gitdir: x\n")],
        &[],
        "/w/repo/sub",
    );
    assert_eq!(discover(&fs), Some(at("/w/.ltk.yaml")));
}

#[test]
fn test_no_config_is_the_built_in_allow_all_with_gos_note() {
    let fs = tree(&[], &["/w/a"], "/w/a");
    assert_eq!(discover(&fs), None);
    let empty = Config::empty();
    assert_eq!(empty.defaults.on_parse_error, Action::Allow);
    let note = format!("ltk: {}\n", catalog().message(&NoConfig));
    // Go's note lists three names ltk no longer reads (ruling Q11).
    let go = include_str!("../fixtures/go/no-config-note.txt");
    assert_eq!(
        note,
        go.replace(
            ", llm-tool-killer.yaml, .llm-tool-killer.yaml, .config/llm-tool-killer.yaml",
            ""
        )
    );
}

#[test]
fn test_a_config_is_read_through_the_seam() {
    let fs = tree(
        &[
            ("/w/.ltk.yaml", "schema_version: 2\n"),
            ("/w/bad.yaml", "schema_version: 3\n"),
        ],
        &[],
        "/w",
    );
    assert_eq!(read(&fs, &at("/w/.ltk.yaml")), Ok(Config::empty()));
    assert!(matches!(
        read(&fs, &at("/w/bad.yaml")),
        Err(ReadError::Refused(_))
    ));
    assert!(matches!(
        read(&fs, &at("/w/missing.yaml")),
        Err(ReadError::Unreadable { path, .. }) if Path::new(&path) == at("/w/missing.yaml")
    ));
}
