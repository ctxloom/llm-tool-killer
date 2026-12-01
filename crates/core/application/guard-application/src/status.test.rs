//! `manage status` over a fake engine on a temporary tree: where it looks,
//! what it says of each file, and that it changes nothing.

use std::path::{Path, PathBuf};

use file_system::{Fs, Perms, Rooted};
use guard_ports::{
    Engine, EngineError, HookSource, HookStatus, Installed, RuleCounter, Starters, Uninstalled,
};
use serde_json::json;

use super::{status, EngineStatus, FileScope, Status};
use crate::Services;

/// An engine whose settings are a text file, `.fake/settings.json` (the
/// user's under home), whose hook is the line `hook: <command>`, stale when
/// the text says `stale`, and not ltk's way when it says `by hand`; a file
/// that says `broken` cannot be read.
struct Fake(&'static str);

impl Engine for Fake {
    fn name(&self) -> &'static str {
        self.0
    }

    fn detect(&self, _: &dyn Fs, _: &Path) -> bool {
        true
    }

    fn settings_path(
        &self,
        dir: &Path,
        global: bool,
        home: Option<&Path>,
    ) -> Result<PathBuf, EngineError> {
        match (global, home) {
            (true, Some(home)) => Ok(home.join(".fake/settings.json")),
            (true, None) => Err(EngineError::NoHome {
                ext_err_txt: "$HOME is not defined".to_string(),
            }),
            (false, _) => Ok(dir.join(".fake/settings.json")),
        }
    }

    fn hook_command(&self, bin: &str, _: &str) -> String {
        format!("{bin} evaluate")
    }

    fn install(&self, _: &[u8], _: &str) -> Result<Installed, EngineError> {
        unreachable!("status installs nothing")
    }

    fn uninstall(&self, _: &[u8], _: &str) -> Result<Uninstalled, EngineError> {
        unreachable!("status removes nothing")
    }

    fn status(&self, settings: &[u8]) -> Result<Option<HookStatus>, EngineError> {
        let text = String::from_utf8_lossy(settings);
        if text.contains("broken") {
            return Err(EngineError::Parse {
                ext_err_txt: "broken".to_string(),
            });
        }
        Ok(text
            .lines()
            .find_map(|line| line.strip_prefix("hook: "))
            .map(|command| HookStatus {
                command: command.to_string(),
                matcher_current: !text.contains("stale"),
                source: if text.contains("by hand") {
                    HookSource::Other
                } else {
                    HookSource::Ltk
                },
            }))
    }
}

struct NoRules;

impl RuleCounter for NoRules {
    fn count(&self, _: &str) -> Result<usize, String> {
        Ok(0)
    }
}

fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

fn tree(files: &[(&str, &str)]) -> Rooted {
    let fs = Rooted::temp_with_cwd(&at("/w")).expect("a tree");
    for dir in ["/w", "/home"] {
        fs.create_dir_all(&at(dir), os::Mode::DIR)
            .expect("a directory");
    }
    for (path, text) in files {
        let path = at(path);
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
            .expect("a file");
    }
    fs
}

fn asked(fs: &Rooted, engines: &[&dyn Engine], home: Option<&Path>) -> Status {
    let catalog =
        presentation::Catalog::en_us(&[guard_ports::EN_US, crate::EN_US]).expect("catalog");
    status(
        &Services {
            fs,
            engines,
            rules: &NoRules,
            starters: Starters {
                defaults: "",
                empty: "",
            },
            home,
        },
        &|why| catalog.message(why),
    )
}

/// Everything under the tree, with each file's bytes.
fn everything(fs: &Rooted) -> Vec<String> {
    fn walk(fs: &Rooted, dir: &Path, out: &mut Vec<String>) {
        for entry in fs.read_dir(dir).expect("a directory") {
            let path = dir.join(&entry.name);
            if fs.metadata(&path).expect("a file").kind == file_system::Kind::Dir {
                out.push(format!("{}/", path.display()));
                walk(fs, &path, out);
            } else {
                out.push(format!(
                    "{} {:?}",
                    path.display(),
                    fs.read(&path).expect("bytes")
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(fs, &at("/"), &mut out);
    out
}

fn row(
    engine: &str,
    file: &str,
    scope: FileScope,
    hook: Option<(&str, bool, &'static str)>,
) -> EngineStatus {
    EngineStatus {
        engine: engine.to_string(),
        file: file.to_string(),
        scope,
        installed: hook.is_some(),
        command: hook.map(|(command, _, _)| command.to_string()),
        matcher_current: hook.map(|(_, current, _)| current),
        source: hook.map(|(_, _, source)| source),
        error: None,
    }
}

// Each engine's project file, then its user file; each engine in the order
// it is registered.
#[test]
fn test_each_engine_is_reported_for_the_project_and_for_the_user() {
    let fs = tree(&[
        (
            "/w/.fake/settings.json",
            "hook: ltk evaluate --config c.yaml\n",
        ),
        ("/home/.fake/settings.json", "hook: ltk evaluate\nstale\n"),
    ]);
    let home = at("/home");
    let answer = asked(&fs, &[&Fake("fake"), &Fake("other")], Some(&home));
    assert_eq!(answer.format, 1);
    let user = home.join(".fake/settings.json").display().to_string();
    assert_eq!(
        answer.engines,
        [
            row(
                "fake",
                "./.fake/settings.json",
                FileScope::Project,
                Some(("ltk evaluate --config c.yaml", true, "ltk"))
            ),
            row(
                "fake",
                &user,
                FileScope::User,
                Some(("ltk evaluate", false, "ltk"))
            ),
            row(
                "other",
                "./.fake/settings.json",
                FileScope::Project,
                Some(("ltk evaluate --config c.yaml", true, "ltk"))
            ),
            row(
                "other",
                &user,
                FileScope::User,
                Some(("ltk evaluate", false, "ltk"))
            ),
        ]
    );
}

#[test]
fn test_a_file_that_is_not_there_is_reported_not_installed_and_is_not_made() {
    let fs = tree(&[]);
    let before = everything(&fs);
    let home = at("/home");
    let answer = asked(&fs, &[&Fake("fake")], Some(&home));
    assert_eq!(answer.engines.len(), 2);
    for engine in &answer.engines {
        assert!(!engine.installed && engine.error.is_none());
        assert_eq!(
            (&engine.command, engine.matcher_current, engine.source),
            (&None, None, None)
        );
    }
    assert_eq!(everything(&fs), before);
}

#[test]
fn test_a_hook_written_by_hand_is_reported_as_other() {
    let fs = tree(&[("/w/.fake/settings.json", "hook: ltk evaluate\nby hand\n")]);
    let answer = asked(&fs, &[&Fake("fake")], None);
    assert_eq!(answer.engines[0].source, Some("other"));
}

// A file that cannot be read does not hide the others: it is reported as
// not installed, saying why.
#[test]
fn test_a_file_that_cannot_be_read_is_reported_with_its_error_and_the_rest_go_on() {
    let fs = tree(&[
        ("/w/.fake/settings.json", "broken\n"),
        ("/home/.fake/settings.json", "hook: ltk evaluate\n"),
    ]);
    let home = at("/home");
    let answer = asked(&fs, &[&Fake("fake")], Some(&home));
    assert!(!answer.engines[0].installed);
    assert_eq!(
        answer.engines[0].error.as_deref(),
        Some("parse existing settings: broken")
    );
    assert!(answer.engines[1].installed);
}

// With no home there is no user file to look in: the project's alone.
#[test]
fn test_with_no_home_only_the_projects_file_is_reported() {
    let fs = tree(&[]);
    let answer = asked(&fs, &[&Fake("fake")], None);
    assert_eq!(answer.engines.len(), 1);
    assert_eq!(answer.engines[0].scope, FileScope::Project);
}

// The answer as JSON: `format`, and per file the fields the extension reads;
// what is not installed has null where there is nothing to say, and an error
// is there only when there is one.
#[test]
fn test_the_answer_is_the_json_the_extension_reads() {
    let fs = tree(&[("/w/.fake/settings.json", "hook: ltk evaluate\nstale\n")]);
    let answer = asked(&fs, &[&Fake("fake")], None);
    assert_eq!(
        serde_json::to_value(&answer).expect("JSON"),
        json!({
            "format": 1,
            "engines": [{
                "engine": "fake",
                "file": "./.fake/settings.json",
                "scope": "project",
                "installed": true,
                "command": "ltk evaluate",
                "matcher_current": false,
                "source": "ltk",
            }]
        })
    );
    let none = asked(&tree(&[]), &[&Fake("fake")], None);
    assert_eq!(
        serde_json::to_value(&none).expect("JSON")["engines"][0],
        json!({
            "engine": "fake",
            "file": "./.fake/settings.json",
            "scope": "project",
            "installed": false,
            "command": null,
            "matcher_current": null,
            "source": null,
        })
    );
}
