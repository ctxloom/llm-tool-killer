//! `check` over fake sources: what it loads, expands, validates and says.

use coded_diagnostic::Diagnostic;
use command_rules::Config;
use guard_ports::config::{Loaded, RulesSource, Submodules, Unloaded, Words};
use guard_ports::{Environment, Frontend, NoWrappers};
use posix_frontend::PosixFrontend;
use presentation::Catalog;

use super::{check, CheckRequest, Wiring};
use crate::{Refused, Target};

struct Rules(Result<(Option<String>, String), &'static str>);

impl RulesSource for Rules {
    fn load(&self, _explicit: Option<&str>, _upgrade: bool) -> Result<Loaded, Unloaded> {
        match &self.0 {
            Ok((path, yaml)) => Ok(Loaded {
                path: path.clone(),
                config: rules_config::inspect(yaml).config.expect("a config"),
                generation: None,
                upgraded: None,
                note: path
                    .is_none()
                    .then(|| Box::new(rules_config::NoConfig) as Box<dyn Diagnostic>),
            }),
            Err("failed") => Err(Unloaded::Failed(Box::new(rules_config::NoConfig))),
            Err(_) => Err(Unloaded::Declined(Box::new(rules_config::NoConfig))),
        }
    }
}

struct Modules(Result<Vec<String>, ()>);

impl Submodules for Modules {
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        self.0
            .clone()
            .map_err(|()| Box::new(rules_config::NoConfig) as Box<dyn Diagnostic>)
    }
}

struct Env;

impl Environment for Env {
    fn var(&self, _name: &str) -> Option<String> {
        None
    }

    fn home_of(&self, _user: &str) -> Option<String> {
        None
    }
}

struct Said(Catalog);

impl Words for Said {
    fn message(&self, d: &dyn Diagnostic) -> String {
        self.0.message(d)
    }

    fn fix(&self, d: &dyn Diagnostic) -> Option<String> {
        self.0.fix(d)
    }
}

fn run(
    rules: Rules,
    modules: Modules,
    target: Target<'_>,
    shell: Option<&str>,
) -> Result<super::Checked, Refused> {
    let words = Said(
        Catalog::en_us(&[command_rules::EN_US, rules_config::EN_US, crate::EN_US])
            .expect("catalog"),
    );
    #[derive(Clone)]
    struct EnvOwned;
    impl Environment for EnvOwned {
        fn var(&self, _name: &str) -> Option<String> {
            None
        }

        fn home_of(&self, _user: &str) -> Option<String> {
            None
        }
    }
    let posix = PosixFrontend::new(EnvOwned);
    let frontends: [&dyn Frontend; 1] = [&posix];
    let wiring = Wiring {
        rules: &rules,
        submodules: &modules,
        frontends: &frontends,
        wrappers: &NoWrappers,
        environment: &Env,
        words: &words,
        denials: None,
    };
    check(
        CheckRequest {
            target,
            config: None,
            shell,
            upgrade: false,
        },
        &wiring,
    )
}

fn found(yaml: &str) -> Rules {
    Rules(Ok((Some("/w/.ltk.yaml".to_string()), yaml.to_string())))
}

#[test]
fn test_no_config_is_an_ungated_allow_with_the_note() {
    let checked = run(
        Rules(Ok((None, String::new()))),
        Modules(Ok(vec![])),
        Target::Command("git push --force"),
        None,
    )
    .expect("an answer");
    assert_eq!(checked.answer.decision, "allow");
    assert!(!checked.answer.gating);
    assert_eq!(checked.answer.config_path, None);
    assert_eq!(
        checked.note.expect("a note").code(),
        "rules-config-no-config"
    );
}

#[test]
fn test_an_unknown_shell_is_declined_before_anything_is_loaded() {
    let refused = run(
        found(""),
        Modules(Ok(vec![])),
        Target::Command("ls"),
        Some("fish"),
    );
    let Err(Refused::Declined(why)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(why.code(), "guard-application-unknown-shell");
}

#[test]
fn test_a_config_that_fails_or_is_refused_is_a_failure_or_a_decline() {
    let failed = run(
        Rules(Err("failed")),
        Modules(Ok(vec![])),
        Target::Command("ls"),
        None,
    );
    assert!(matches!(failed, Err(Refused::Failed(_))));
    let declined = run(
        Rules(Err("declined")),
        Modules(Ok(vec![])),
        Target::Command("ls"),
        None,
    );
    assert!(matches!(declined, Err(Refused::Declined(_))));
}

#[test]
fn test_submodules_that_cannot_be_found_out_fail_the_check() {
    let failed = run(found(""), Modules(Err(())), Target::Command("ls"), None);
    assert!(matches!(failed, Err(Refused::Failed(_))));
}

#[test]
fn test_at_submodules_is_expanded_before_a_file_edit_is_decided() {
    let yaml = "path_rules:\n  - id: subs\n    message: no\n    match: {path: ['@submodules']}\n";
    let denied = run(
        found(yaml),
        Modules(Ok(vec!["libs/a".to_string()])),
        Target::Path("libs/a/x.go"),
        None,
    )
    .expect("an answer");
    assert_eq!(denied.answer.decision, "deny");
    assert_eq!(denied.answer.rule_id.as_deref(), Some("subs"));
    assert_eq!(denied.answer.rule_kind, Some("path"));
    let allowed = run(
        found(yaml),
        Modules(Ok(vec![])),
        Target::Path("libs/a/x.go"),
        None,
    )
    .expect("an answer");
    assert_eq!(allowed.answer.decision, "allow");
}

#[test]
fn test_the_answer_says_which_rule_in_which_list_and_how() {
    let yaml =
        "rules:\n  - id: a\n    message: m\n    match: {command: [ls]}\n  - id: b\n    mode: \
                confirm\n    message: m\n    match: {command: [rm]}\n    window_seconds: 9\n";
    let checked = run(
        found(yaml),
        Modules(Ok(vec![])),
        Target::Command("rm x"),
        None,
    )
    .expect("an answer");
    let answer = checked.answer;
    assert_eq!(
        (
            answer.rule_id.as_deref(),
            answer.rule_index,
            answer.mode,
            answer.confirmable
        ),
        (Some("b"), Some(1), Some("confirm"), true)
    );
    assert_eq!(
        (answer.window_seconds, answer.delay_seconds),
        (Some(9), Some(0))
    );
    assert_eq!(answer.shell, Some("bash"));
}

#[test]
fn test_a_command_is_an_allow_that_no_rule_names() {
    let checked =
        run(found(""), Modules(Ok(vec![])), Target::Command("ls"), None).expect("an answer");
    assert_eq!(checked.answer.decision, "allow");
    assert!(checked.answer.rule_id.is_none() && checked.answer.gating);
    assert!(Config::empty().rules.is_empty());
}
