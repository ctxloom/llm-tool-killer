//! `manage` over a fake engine on a temporary tree: the order of what it
//! says, what it writes and what it leaves alone. The binary's acceptance
//! tests hold the whole of it to Go ltk's recorded answers with the real
//! engine.

use std::path::{Path, PathBuf};

use file_system::{Fs, Perms, Rooted};
use guard_ports::{
    Engine, EngineError, Installed, MatcherUpgrade, RuleCounter, Starters, Uninstalled,
};

use super::{
    install, uninstall, Action, Existing, ManageError, Notice, Request, Scope, Services, Starter,
    Write,
};

const DEFAULTS: &str = "rules: [a, b]\n";
const EMPTY: &str = "# empty\n";

/// An engine whose settings are a text file, `.fake/settings.json` (the
/// user's under home), found by a `.fake` directory; its hook is the line
/// `hook: <command>`.
struct Fake;

impl Engine for Fake {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn detect(&self, fs: &dyn Fs, dir: &Path) -> bool {
        fs.metadata(&dir.join(".fake"))
            .is_ok_and(|m| m.kind == file_system::Kind::Dir)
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

    fn hook_command(&self, bin: &str, config: &str) -> String {
        if config.is_empty() {
            format!("{bin} evaluate")
        } else {
            format!("{bin} evaluate --config {config}")
        }
    }

    fn install(&self, settings: &[u8], command: &str) -> Result<Installed, EngineError> {
        let text = String::from_utf8_lossy(settings);
        let line = format!("hook: {command}\n");
        let (settings, upgraded) = if text.contains(&line) {
            (text.into_owned(), None)
        } else if text.contains("hook: old\n") {
            (
                text.replace("hook: old\n", &line),
                Some(MatcherUpgrade {
                    old: "old".to_string(),
                    new: "new".to_string(),
                }),
            )
        } else {
            (format!("{text}{line}"), None)
        };
        Ok(Installed {
            settings: settings.into_bytes(),
            upgraded,
        })
    }

    fn status(&self, _: &[u8]) -> Result<Option<guard_ports::HookStatus>, EngineError> {
        unreachable!("install and uninstall do not ask for it")
    }

    fn uninstall(&self, settings: &[u8], command: &str) -> Result<Uninstalled, EngineError> {
        let text = String::from_utf8_lossy(settings);
        let line = format!("hook: {command}\n");
        Ok(Uninstalled {
            removed: text.contains(&line),
            settings: text.replace(&line, "").into_bytes(),
        })
    }
}

/// Counts the rules a text holds as the lines of `rules: [` items: two for
/// DEFAULTS, none for EMPTY; a text that says `broken` does not parse.
struct Count;

impl RuleCounter for Count {
    fn count(&self, text: &str) -> Result<usize, String> {
        if text.contains("broken") {
            Err("broken".to_string())
        } else if text.contains("rules: [a, b]") {
            Ok(2)
        } else {
            Ok(0)
        }
    }
}

/// `/w` under the host's top, so a path is absolute on every host.
fn at(path: &str) -> PathBuf {
    Path::new(os::host().flavor().top()).join(path.trim_start_matches('/'))
}

/// A temporary tree whose working directory is `/w`, with `.fake` there and
/// these files.
fn tree(files: &[(&str, &str)]) -> Rooted {
    let fs = Rooted::temp_with_cwd(&at("/w")).expect("a tree");
    for dir in ["/w", "/w/.fake", "/home"] {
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

fn request() -> Request {
    Request {
        engine: None,
        settings: None,
        bin: "ltk".to_string(),
        config: ".ltk/config.yaml".to_string(),
        scope: Scope::Project,
        write: Write::Apply,
        starter: Starter::Defaults,
        existing: Existing::Keep,
    }
}

/// What `run` said and returned.
struct Done {
    said: Vec<Notice>,
    result: Result<Option<Vec<u8>>, ManageError>,
}

fn run(fs: &Rooted, request: &Request, action: Action) -> Done {
    let home = at("/home");
    let services = Services {
        fs,
        engines: &[&Fake],
        rules: &Count,
        starters: Starters {
            defaults: DEFAULTS,
            empty: EMPTY,
        },
        home: Some(&home),
    };
    let mut said = Vec::new();
    let result = action(&services, request, &mut |notice| said.push(notice));
    Done { said, result }
}

/// Every file and directory of `fs`, relative to its top, with each file's
/// bytes and mode.
fn everything(fs: &Rooted) -> Vec<String> {
    fn walk(fs: &Rooted, dir: &Path, out: &mut Vec<String>) {
        for entry in fs.read_dir(dir).expect("a directory") {
            let path = dir.join(&entry.name);
            let meta = fs.metadata(&path).expect("a file");
            if meta.kind == file_system::Kind::Dir {
                out.push(format!("{}/", path.display()));
                walk(fs, &path, out);
            } else {
                let bytes = fs.read(&path).expect("bytes");
                out.push(format!(
                    "{} {:?} {:o}",
                    path.display(),
                    String::from_utf8_lossy(&bytes),
                    meta.mode.map_or(0, |m| m.bits())
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(fs, &at("/"), &mut out);
    out
}

fn read(fs: &Rooted, path: &str) -> String {
    fs.read_to_string(&at(path)).expect("a file")
}

#[test]
fn test_install_scaffolds_then_merges_and_says_so_in_order() {
    let fs = tree(&[]);
    let done = run(&fs, &request(), install);
    assert_eq!(done.result, Ok(None));
    assert_eq!(
        done.said,
        [
            Notice::RulesWritten {
                path: ".ltk/config.yaml".to_string()
            },
            Notice::Installed {
                engine: "fake".to_string(),
                settings: "./.fake/settings.json".to_string(),
                command: "ltk evaluate --config .ltk/config.yaml".to_string(),
            }
        ]
    );
    assert_eq!(read(&fs, "/w/.ltk/config.yaml"), DEFAULTS);
    assert_eq!(
        read(&fs, "/w/.fake/settings.json"),
        "hook: ltk evaluate --config .ltk/config.yaml\n"
    );
}

// `--print` is a dry run: nothing is made, nothing is changed, and what
// would be written is what comes back.
#[test]
fn test_print_writes_nothing_at_all() {
    let fs = tree(&[("/w/.ltk/config.yaml", "mine\n")]);
    let before = everything(&fs);
    let preview = Request {
        write: Write::Preview,
        existing: Existing::Replace,
        ..request()
    };
    let done = run(&fs, &preview, install);
    assert_eq!(
        done.result,
        Ok(Some(
            b"hook: ltk evaluate --config .ltk/config.yaml\n".to_vec()
        ))
    );
    assert_eq!(done.said, []);
    assert_eq!(everything(&fs), before);
    // Not even the scaffold of a config that is not there.
    let fs = tree(&[]);
    let before = everything(&fs);
    assert!(run(&fs, &preview, install).result.is_ok());
    assert_eq!(everything(&fs), before);
}

#[test]
fn test_a_blank_bin_is_refused_by_both_before_anything_is_touched() {
    for bin in ["", "  ", "\t\n"] {
        let actions: [Action; 2] = [install, uninstall];
        for action in actions {
            let fs = tree(&[]);
            let before = everything(&fs);
            let done = run(
                &fs,
                &Request {
                    bin: bin.to_string(),
                    ..request()
                },
                action,
            );
            assert_eq!(done.result, Err(ManageError::BinBlank), "{bin:?}");
            assert_eq!(done.said, []);
            assert_eq!(everything(&fs), before);
        }
    }
}

#[test]
fn test_the_engine_is_named_exactly_or_detected() {
    let fs = tree(&[]);
    let named = Request {
        engine: Some("Fake".to_string()),
        ..request()
    };
    assert_eq!(
        run(&fs, &named, install).result,
        Err(ManageError::UnknownEngine {
            name: "Fake".to_string()
        })
    );
    fs.remove_dir_all(&at("/w/.fake")).expect("removed");
    assert_eq!(
        run(&fs, &request(), install).result,
        Err(ManageError::NoEngineDetected)
    );
    // Named, it needs no detection.
    let named = Request {
        engine: Some("fake".to_string()),
        config: String::new(),
        ..request()
    };
    assert_eq!(run(&fs, &named, install).result, Ok(None));
}

#[test]
fn test_an_existing_rules_file_is_kept_and_said_so() {
    let fs = tree(&[("/w/.ltk/config.yaml", "mine\n")]);
    let done = run(&fs, &request(), install);
    assert_eq!(done.result, Ok(None));
    assert_eq!(
        done.said[0],
        Notice::RulesKept {
            path: ".ltk/config.yaml".to_string()
        }
    );
    assert_eq!(read(&fs, "/w/.ltk/config.yaml"), "mine\n");
}

// --force backs up first, with the mode the source had, and the new file is
// the starter's at 0644.
#[test]
fn test_force_backs_the_rules_file_up_keeping_its_mode() {
    let fs = tree(&[("/w/.ltk/config.yaml", "mine\n")]);
    fs.set_permissions(&at("/w/.ltk/config.yaml"), os::Mode::from_bits(0o600))
        .expect("a mode");
    let force = Request {
        existing: Existing::Replace,
        starter: Starter::Empty,
        ..request()
    };
    let done = run(&fs, &force, install);
    assert_eq!(done.result, Ok(None));
    assert_eq!(
        done.said[..2],
        [
            Notice::RulesBackedUp {
                backup: ".ltk/config.yaml.bak".to_string()
            },
            Notice::RulesWritten {
                path: ".ltk/config.yaml".to_string()
            }
        ]
    );
    assert_eq!(read(&fs, "/w/.ltk/config.yaml"), EMPTY);
    let mode = |p: &str| {
        fs.metadata(&at(p))
            .expect("a file")
            .mode
            .expect("a mode")
            .bits()
    };
    assert_eq!(read(&fs, "/w/.ltk/config.yaml.bak"), "mine\n");
    assert_eq!(mode("/w/.ltk/config.yaml.bak"), 0o600);
    assert_eq!(mode("/w/.ltk/config.yaml"), 0o644);
}

// The starter is checked before anything is touched, the backup included.
#[test]
fn test_defaults_that_gate_nothing_are_refused_before_the_backup() {
    struct NoRules;
    impl RuleCounter for NoRules {
        fn count(&self, _: &str) -> Result<usize, String> {
            Ok(0)
        }
    }
    let fs = tree(&[("/w/.ltk/config.yaml", "mine\n")]);
    let before = everything(&fs);
    let home = at("/home");
    let services = Services {
        fs: &fs,
        engines: &[&Fake],
        rules: &NoRules,
        starters: Starters {
            defaults: DEFAULTS,
            empty: EMPTY,
        },
        home: Some(&home),
    };
    let force = Request {
        existing: Existing::Replace,
        ..request()
    };
    let error = install(&services, &force, &mut |_| {}).expect_err("refused");
    assert_eq!(
        error,
        ManageError::DefaultsEmpty {
            path: ".ltk/config.yaml".to_string()
        }
    );
    assert_eq!(everything(&fs), before);
    // An empty starter is deliberately empty, and is not counted.
    let empty = Request {
        starter: Starter::Empty,
        ..force
    };
    assert!(install(&services, &empty, &mut |_| {}).is_ok());
}

#[test]
fn test_defaults_that_do_not_parse_are_a_bug_and_refused() {
    let fs = tree(&[]);
    let home = at("/home");
    let services = Services {
        fs: &fs,
        engines: &[&Fake],
        rules: &Count,
        starters: Starters {
            defaults: "broken",
            empty: EMPTY,
        },
        home: Some(&home),
    };
    assert_eq!(
        install(&services, &request(), &mut |_| {}),
        Err(ManageError::DefaultsUnparseable {
            ext_err_txt: "broken".to_string()
        })
    );
}

// A global install is consulted in every project, so a relative --config is
// dropped from the hook, and said; an absolute one stays; the scaffold still
// follows the flag.
#[test]
fn test_global_drops_a_relative_config_from_the_hook_and_says_so() {
    let fs = tree(&[]);
    let global = Request {
        scope: Scope::Global,
        engine: Some("fake".to_string()),
        ..request()
    };
    let done = run(&fs, &global, install);
    assert_eq!(done.result, Ok(None));
    assert_eq!(
        done.said[0],
        Notice::GlobalDropsConfig {
            config: ".ltk/config.yaml".to_string()
        }
    );
    assert_eq!(
        read(&fs, "/home/.fake/settings.json"),
        "hook: ltk evaluate\n"
    );
    assert_eq!(read(&fs, "/w/.ltk/config.yaml"), DEFAULTS);
    let absolute = Request {
        config: at("/abs/c.yaml").display().to_string(),
        ..global
    };
    let done = run(&fs, &absolute, install);
    assert!(!done
        .said
        .iter()
        .any(|n| matches!(n, Notice::GlobalDropsConfig { .. })));
    assert!(read(&fs, "/home/.fake/settings.json").contains("--config"));
}

#[test]
fn test_an_upgraded_matcher_is_said_before_the_install() {
    let fs = tree(&[("/w/.fake/settings.json", "hook: old\n")]);
    let request = Request {
        config: String::new(),
        ..request()
    };
    let done = run(&fs, &request, install);
    assert_eq!(
        done.said[0],
        Notice::MatcherUpgraded {
            old: "old".to_string(),
            new: "new".to_string()
        }
    );
}

#[test]
fn test_uninstall_removes_the_hook_and_says_so() {
    let fs = tree(&[(
        "/w/.fake/settings.json",
        "keep\nhook: ltk evaluate --config .ltk/config.yaml\n",
    )]);
    let done = run(&fs, &request(), uninstall);
    assert_eq!(done.result, Ok(None));
    assert_eq!(
        done.said,
        [Notice::Removed {
            engine: "fake".to_string(),
            path: "./.fake/settings.json".to_string()
        }]
    );
    assert_eq!(read(&fs, "/w/.fake/settings.json"), "keep\n");
}

// Nothing matched: nothing is rewritten, whatever the settings hold.
#[test]
fn test_uninstall_that_finds_nothing_rewrites_nothing() {
    let fs = tree(&[("/w/.fake/settings.json", "keep\n")]);
    let before = everything(&fs);
    let done = run(&fs, &request(), uninstall);
    assert_eq!(done.result, Ok(None));
    assert!(matches!(done.said[..], [Notice::NoMatchingHook { .. }]));
    assert_eq!(everything(&fs), before);
    // No settings file at all.
    let fs = tree(&[]);
    let before = everything(&fs);
    let done = run(&fs, &request(), uninstall);
    assert!(matches!(done.said[..], [Notice::NothingToUninstall { .. }]));
    assert_eq!(everything(&fs), before);
    // And uninstall never scaffolds.
    assert!(fs.metadata(&at("/w/.ltk")).is_err());
}

#[test]
fn test_uninstall_print_shows_what_would_be_left_and_changes_nothing() {
    let fs = tree(&[(
        "/w/.fake/settings.json",
        "keep\nhook: ltk evaluate --config .ltk/config.yaml\n",
    )]);
    let before = everything(&fs);
    let preview = Request {
        write: Write::Preview,
        ..request()
    };
    assert_eq!(
        run(&fs, &preview, uninstall).result,
        Ok(Some(b"keep\n".to_vec()))
    );
    assert_eq!(everything(&fs), before);
}

#[test]
fn test_a_settings_file_keeps_its_mode_and_a_new_one_is_0644() {
    let fs = tree(&[("/w/.fake/settings.json", "keep\n")]);
    fs.set_permissions(&at("/w/.fake/settings.json"), os::Mode::from_bits(0o600))
        .expect("a mode");
    let no_config = Request {
        config: String::new(),
        ..request()
    };
    assert!(run(&fs, &no_config, install).result.is_ok());
    let mode = |p: &str| {
        fs.metadata(&at(p))
            .expect("a file")
            .mode
            .expect("a mode")
            .bits()
    };
    assert_eq!(mode("/w/.fake/settings.json"), 0o600);
    let fs = tree(&[]);
    assert!(run(&fs, &no_config, install).result.is_ok());
    assert_eq!(
        fs.metadata(&at("/w/.fake/settings.json"))
            .expect("a file")
            .mode
            .expect("a mode")
            .bits(),
        0o644
    );
}

// The engine that produces nothing is refused rather than written.
#[test]
fn test_settings_that_come_out_empty_are_never_written() {
    struct Empty;
    impl Engine for Empty {
        fn name(&self) -> &'static str {
            "empty"
        }
        fn detect(&self, _: &dyn Fs, _: &Path) -> bool {
            true
        }
        fn settings_path(
            &self,
            dir: &Path,
            _: bool,
            _: Option<&Path>,
        ) -> Result<PathBuf, EngineError> {
            Ok(dir.join("s.json"))
        }
        fn hook_command(&self, bin: &str, _: &str) -> String {
            bin.to_string()
        }
        fn install(&self, _: &[u8], _: &str) -> Result<Installed, EngineError> {
            Ok(Installed {
                settings: Vec::new(),
                upgraded: None,
            })
        }
        fn uninstall(&self, _: &[u8], _: &str) -> Result<Uninstalled, EngineError> {
            unreachable!()
        }
        fn status(&self, _: &[u8]) -> Result<Option<guard_ports::HookStatus>, EngineError> {
            unreachable!()
        }
    }
    let fs = tree(&[]);
    let services = Services {
        fs: &fs,
        engines: &[&Empty],
        rules: &Count,
        starters: Starters {
            defaults: DEFAULTS,
            empty: EMPTY,
        },
        home: None,
    };
    let request = Request {
        config: String::new(),
        ..request()
    };
    assert!(matches!(
        install(&services, &request, &mut |_| {}),
        Err(ManageError::EmptySettings { .. })
    ));
    assert!(fs.metadata(&at("/w/s.json")).is_err());
}
