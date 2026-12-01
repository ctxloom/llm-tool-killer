//! The catalog: every diagnostic's message, under the crate's name, in
//! Go's words.

use super::{diagnostic_samples, ManageError, Notice};

#[test]
fn test_every_code_is_under_the_crates_name_with_its_message() {
    let (name, text) = crate::EN_US;
    assert_eq!(name, env!("CARGO_PKG_NAME"));
    assert_eq!(
        coded_diagnostic::catalog::check(name, text, &diagnostic_samples()),
        []
    );
}

fn catalog() -> presentation::Catalog {
    presentation::Catalog::en_us(&[crate::EN_US, guard_ports::EN_US]).expect("the catalog")
}

#[test]
fn test_each_notice_is_in_gos_words() {
    let s = |v: &str| v.to_string();
    for (notice, go) in [
        (
            Notice::GlobalDropsConfig {
                config: s(".ltk/config.yaml"),
            },
            "--global installs apply in every project, so the hook is installed without --config .ltk/config.yaml; each project's rules are found by evaluate's own search",
        ),
        (
            Notice::MatcherUpgraded {
                old: s("Bash"),
                new: s("Bash|Edit"),
            },
            "upgraded the installed hook's matcher (\"Bash\" \u{2192} \"Bash|Edit\")",
        ),
        (
            Notice::Installed {
                engine: s("claude-code"),
                settings: s(".claude/settings.json"),
                command: s("ltk evaluate"),
            },
            "installed hook for claude-code\n  settings: .claude/settings.json\n  command:  ltk evaluate",
        ),
        (
            Notice::NothingToUninstall { path: s("s.json") },
            "nothing to uninstall (s.json not found)",
        ),
        (
            Notice::NoMatchingHook { path: s("s.json") },
            "no matching hook found in s.json (nothing removed)",
        ),
        (
            Notice::Removed {
                engine: s("claude-code"),
                path: s("s.json"),
            },
            "removed hook for claude-code from s.json",
        ),
        (
            Notice::RulesKept { path: s("c.yaml") },
            "c.yaml already exists \u{2014} keeping your rules (use --force to overwrite; the old file is backed up to c.yaml.bak)",
        ),
        (
            Notice::RulesBackedUp {
                backup: s("c.yaml.bak"),
            },
            "backed up existing rules to c.yaml.bak before overwriting",
        ),
        (
            Notice::RulesWritten { path: s("c.yaml") },
            "wrote rules file c.yaml (edit it to taste)",
        ),
    ] {
        assert_eq!(catalog().message(&notice), go);
    }
}

#[test]
fn test_each_refusal_is_in_gos_words() {
    let s = |v: &str| v.to_string();
    for (error, go) in [
        (
            ManageError::BinBlank,
            "--bin must name the ltk invocation the hook should run: an empty value builds a hook command that can never execute, and Claude Code treats a failed hook as an allow",
        ),
        (
            ManageError::UnknownEngine { name: s("bogus") },
            "unknown engine \"bogus\"",
        ),
        (
            ManageError::NoEngineDetected,
            "no LLM agent config detected here; pass --engine to choose one",
        ),
        (
            ManageError::EmptySettings { path: s("s.json") },
            "refusing to write an empty s.json (the engine produced no settings)",
        ),
        (
            ManageError::DefaultsEmpty { path: s("c.yaml") },
            "refusing to write c.yaml: the built-in default rule set contains no rules, which would install a guard that allows everything (use --no-default-rules for a deliberately empty config)",
        ),
        (
            ManageError::DefaultsUnparseable {
                ext_err_txt: s("x"),
            },
            "the built-in default rules do not parse (this is a bug in ltk): x",
        ),
        (
            ManageError::Engine(guard_ports::EngineError::NotAnArray {
                key: s("PreToolUse"),
            }),
            "settings field \"PreToolUse\" is not an array",
        ),
    ] {
        assert_eq!(catalog().message(&error), go);
    }
}
