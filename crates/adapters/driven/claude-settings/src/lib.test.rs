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
    assert!(checked > 80, "the recorded cases are there: {checked}");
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
        // The hook just installed is the last of the entries.
        let entries = document["hooks"]["PreToolUse"].as_array().expect("entries");
        let go = entries[entries.len() - 1]["hooks"][0]["command"]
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
        Ok(PathBuf::from(".claude/settings.json"))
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

// ------------------------------------------------------------------ status

use guard_ports::{HookSource, HookStatus};

const CURRENT_MATCHER: &str = "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit";

fn status(settings: &str) -> Result<Option<HookStatus>, EngineError> {
    ClaudeCode.status(settings.as_bytes())
}

fn hook(command: &str, source: HookSource, matcher_current: bool) -> Option<HookStatus> {
    Some(HookStatus {
        command: command.to_string(),
        matcher_current,
        source,
    })
}

// What `manage install` writes is reported as installed, current and ltk's,
// for each command it can write.
#[test]
fn test_what_install_writes_is_installed_current_and_ltks() {
    for command in [
        "ltk evaluate",
        "ltk evaluate --config .ltk/config.yaml",
        "/usr/local/bin/ltk evaluate --config \"a b.yaml\"",
    ] {
        let written = ClaudeCode.install(b"", command).expect("merged").settings;
        assert_eq!(
            ClaudeCode.status(&written),
            Ok(hook(command, HookSource::Ltk, true)),
            "{command}"
        );
    }
}

#[test]
fn test_no_settings_and_settings_without_the_hook_report_none() {
    for settings in [
        "",
        "  \n",
        "{}",
        r#"{"model": "opus"}"#,
        r#"{"hooks": {"PostToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}"#,
        r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "other evaluate"}]}]}}"#,
        r#"{"hooks": {"PreToolUse": ["x", 3, {"hooks": 1}]}}"#,
        r#"{"hooks": null}"#,
    ] {
        assert_eq!(status(settings), Ok(None), "{settings}");
    }
}

// An installed hook under an older matcher is installed, and not current:
// the tools added since are ungated.
#[test]
fn test_a_stale_matcher_is_installed_and_not_current() {
    let old = r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}"#;
    assert_eq!(
        status(old),
        Ok(hook("ltk evaluate", HookSource::Ltk, false))
    );
    let not_a_string = r#"{"hooks": {"PreToolUse": [{"matcher": 5, "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}"#;
    assert_eq!(
        status(not_a_string),
        Ok(hook("ltk evaluate", HookSource::Other, false))
    );
    let current = format!(
        r#"{{"hooks": {{"PreToolUse": [{{"matcher": "{CURRENT_MATCHER}", "hooks": [{{"type": "command", "command": "ltk evaluate"}}]}}]}}}}"#
    );
    assert_eq!(
        status(&current),
        Ok(hook("ltk evaluate", HookSource::Ltk, true))
    );
}

// Not the way install writes it: an entry beside other hooks, one with other
// keys, a hook of another type.
#[test]
fn test_a_hook_written_another_way_is_reported_as_other() {
    let beside = format!(
        r#"{{"hooks": {{"PreToolUse": [{{"matcher": "{CURRENT_MATCHER}", "hooks": [{{"type": "command", "command": "other"}}, {{"type": "command", "command": "ltk evaluate"}}]}}]}}}}"#
    );
    assert_eq!(
        status(&beside),
        Ok(hook("ltk evaluate", HookSource::Other, true))
    );
    let timeout = format!(
        r#"{{"hooks": {{"PreToolUse": [{{"matcher": "{CURRENT_MATCHER}", "hooks": [{{"type": "command", "command": "ltk evaluate", "timeout": 5}}]}}]}}}}"#
    );
    assert_eq!(
        status(&timeout),
        Ok(hook("ltk evaluate", HookSource::Other, true))
    );
    let extra_key = format!(
        r#"{{"hooks": {{"PreToolUse": [{{"matcher": "{CURRENT_MATCHER}", "note": 1, "hooks": [{{"type": "command", "command": "ltk evaluate"}}]}}]}}}}"#
    );
    assert_eq!(
        status(&extra_key),
        Ok(hook("ltk evaluate", HookSource::Other, true))
    );
}

// The first of ltk's hooks is the one reported.
#[test]
fn test_the_first_hook_of_ltks_is_the_one_reported() {
    let two = r#"{"hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "ltk evaluate --config a.yaml"}]}, {"matcher": "Edit", "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}"#;
    assert_eq!(
        status(two),
        Ok(hook("ltk evaluate --config a.yaml", HookSource::Ltk, false))
    );
}

#[test]
fn test_settings_that_cannot_be_read_are_refused_as_install_refuses_them() {
    assert!(matches!(status("{"), Err(EngineError::Parse { .. })));
    assert!(matches!(status("[]"), Err(EngineError::Parse { .. })));
    assert!(matches!(
        status(r#"{"hooks": 1}"#),
        Err(EngineError::NotAnObject { .. })
    ));
    assert!(matches!(
        status(r#"{"hooks": {"PreToolUse": {}}}"#),
        Err(EngineError::NotAnArray { .. })
    ));
}

// A status reads: the document it was given is as it was.
#[test]
fn test_status_changes_nothing_it_is_given() {
    let settings = br#"{"b": 1, "a": 2}"#.to_vec();
    let before = settings.clone();
    let _ = ClaudeCode.status(&settings);
    assert_eq!(settings, before);
}
