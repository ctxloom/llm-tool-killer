//! The engine held to Go ltk 0.7: what its merge and removal make of each
//! settings document of fixtures/go/manage.jsonl (Go's own answers,
//! recorded by scripts/go-ltk-manage-fixtures.py), byte for byte; the hook
//! command it builds for each `--config`; the paths it uses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use guard_ports::{Engine, EngineError};
use serde::Deserialize;

use super::{ClaudeCode, NAME};

/// One recorded case, as far as the engine is concerned.
#[derive(Deserialize, Debug)]
struct Case {
    name: String,
    steps: Vec<Vec<String>>,
    files: BTreeMap<String, String>,
    results: Vec<Step>,
}

#[derive(Deserialize, Debug)]
struct Step {
    exit: i32,
    stdout: String,
}

fn cases() -> Vec<Case> {
    include_str!("../fixtures/go/manage.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect()
}

const SETTINGS: &str = ".claude/settings.json";
const HOOK: &str = "ltk evaluate";

// The `--print` of each recorded settings case is the engine's output: the
// bytes Go writes for the merge, or for the removal (a removal that finds
// nothing prints the document as it would be written all the same), and a
// document Go refuses is one the engine refuses.
#[test]
fn test_every_recorded_settings_case_merges_and_removes_as_go_does() {
    let mut checked = 0;
    for case in cases()
        .iter()
        .filter(|case| case.name.starts_with("settings/"))
        .filter(|case| {
            case.name.ends_with("install-print") || case.name.ends_with("uninstall-print")
        })
    {
        let settings = case
            .files
            .get(SETTINGS)
            .map_or(&b""[..], |text| text.as_bytes());
        let go = &case.results[0];
        let ours = if case.name.ends_with("uninstall-print") {
            // No file: Go says nothing to uninstall, and prints nothing.
            if !case.files.contains_key(SETTINGS) {
                continue;
            }
            ClaudeCode.uninstall(settings, HOOK).map(|u| u.settings)
        } else {
            ClaudeCode.install(settings, HOOK).map(|i| i.settings)
        };
        match (go.exit, ours) {
            (0, Ok(bytes)) => assert_eq!(
                String::from_utf8(bytes).expect("UTF-8"),
                go.stdout,
                "{}",
                case.name
            ),
            (0, Err(error)) => panic!("{}: refused where Go accepts: {error}", case.name),
            // Go refused it, or panicked on it (a top-level null): a refusal.
            (_, Err(_)) => {}
            (code, Ok(_)) => panic!("{}: accepted where Go exits {code}", case.name),
        }
        checked += 1;
    }
    assert!(checked > 120, "the recorded cases are there: {checked}");
}

/// The settings documents Go accepts and this engine refuses: a lone
/// surrogate escape, which Go reads as U+FFFD and serde_json does not read.
const ACCEPTED_BY_GO_ONLY: [&str; 4] = [
    "settings/lone-surrogate/install-print",
    "settings/lone-surrogate/uninstall-print",
    "settings/lone-surrogate/install",
    "settings/lone-surrogate/uninstall",
];

#[test]
fn test_a_lone_surrogate_escape_is_refused_where_go_reads_it_as_the_replacement_character() {
    let case = cases()
        .into_iter()
        .find(|case| case.name == ACCEPTED_BY_GO_ONLY[0])
        .expect("recorded");
    assert_eq!(case.results[0].exit, 0);
    let text = case.files.get(SETTINGS).expect("settings");
    assert!(matches!(
        ClaudeCode.install(text.as_bytes(), HOOK),
        Err(EngineError::Parse { .. })
    ));
}

// The installed matcher is every tool ltk gates, in Go's order; an older one
// is upgraded in place and the upgrade reported.
#[test]
fn test_an_older_matcher_is_upgraded_and_reported() {
    let case = cases()
        .into_iter()
        .find(|case| case.name == "settings/installed-old-matcher/install-print")
        .expect("recorded");
    let settings = case.files.get(SETTINGS).expect("settings");
    let installed = ClaudeCode
        .install(settings.as_bytes(), HOOK)
        .expect("merged");
    let upgrade = installed.upgraded.expect("an upgrade");
    assert_eq!(upgrade.old, "Bash");
    assert_eq!(
        upgrade.new,
        "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit"
    );
    // Installed as it is, nothing is upgraded and the bytes are the same.
    let again = ClaudeCode
        .install(&installed.settings, HOOK)
        .expect("merged");
    assert_eq!(again.upgraded, None);
    assert_eq!(again.settings, installed.settings);
}

#[test]
fn test_uninstall_reports_whether_it_removed_anything() {
    let go = |name: &str| {
        cases()
            .into_iter()
            .find(|case| case.name == name)
            .expect("recorded")
    };
    let installed = go("settings/installed/uninstall-print");
    let settings = installed.files.get(SETTINGS).expect("settings");
    let removed = ClaudeCode
        .uninstall(settings.as_bytes(), HOOK)
        .expect("read");
    assert!(removed.removed);
    assert_eq!(
        String::from_utf8(removed.settings).expect("UTF-8"),
        installed.results[0].stdout
    );
    let only_others = go("settings/only-others/uninstall-print");
    let settings = only_others.files.get(SETTINGS).expect("settings");
    assert!(
        !ClaudeCode
            .uninstall(settings.as_bytes(), HOOK)
            .expect("read")
            .removed
    );
}

// The command an installed hook runs is Go's: `<bin> evaluate`, then
// `--config` with the path quoted for the hook host's shell unless it is
// made only of [A-Za-z0-9._/~-].
#[test]
fn test_the_hook_command_quotes_the_config_as_go_does() {
    let mut checked = 0;
    for case in cases()
        .iter()
        .filter(|case| case.name.starts_with("config/") && case.name.ends_with("/install-print"))
    {
        let args = &case.steps[0];
        let config = &args[args.iter().position(|a| a == "--config").expect("--config") + 1];
        let document: serde_json::Value =
            serde_json::from_str(&case.results[0].stdout).expect("JSON");
        let go = document["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .expect("a command")
            .to_string();
        assert_eq!(ClaudeCode.hook_command("ltk", config), go, "{}", case.name);
        checked += 1;
    }
    assert!(checked >= 12, "{checked}");
    assert_eq!(ClaudeCode.hook_command("ltk", ""), "ltk evaluate");
    // The bin is not quoted: it is the invocation, as written.
    assert_eq!(ClaudeCode.hook_command("my ltk", ""), "my ltk evaluate");
}

fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

#[test]
fn test_the_settings_file_is_the_projects_or_the_users() {
    assert_eq!(NAME, "claude-code");
    assert_eq!(
        ClaudeCode.settings_path(Path::new("."), false, Some(&at("/h"))),
        Ok(Path::new(".").join(".claude/settings.json"))
    );
    assert_eq!(
        ClaudeCode.settings_path(Path::new("."), true, Some(&at("/h"))),
        Ok(at("/h/.claude/settings.json"))
    );
    assert!(matches!(
        ClaudeCode.settings_path(Path::new("."), true, None),
        Err(EngineError::NoHome { .. })
    ));
    // The project's needs no home.
    assert!(ClaudeCode
        .settings_path(Path::new("."), false, None)
        .is_ok());
}

// A project uses Claude Code when it has a `.claude` directory: a file of
// that name is not one.
#[test]
fn test_a_project_is_detected_by_its_claude_directory() {
    use file_system::{Fs, Perms, Rooted};
    let fs = Rooted::temp_with_cwd(&at("/w")).expect("a tree");
    fs.create_dir_all(&at("/w"), os::Mode::DIR)
        .expect("a directory");
    assert!(!ClaudeCode.detect(&fs, Path::new(".")));
    fs.write_atomic(&at("/w/.claude"), b"x", Perms::Exact(os::Mode::FILE))
        .expect("a file");
    assert!(!ClaudeCode.detect(&fs, Path::new(".")));
    fs.remove_file(&at("/w/.claude")).expect("removed");
    fs.create_dir_all(&at("/w/.claude"), os::Mode::DIR)
        .expect("a directory");
    assert!(ClaudeCode.detect(&fs, Path::new(".")));
}
