//! How a decision is reached: the shell a command is parsed as, what an
//! unparseable, truncated or half-parsed command comes to, a panic, and a
//! file edit's rule.

use std::collections::BTreeMap;

use coded_diagnostic::Diagnostic;
use command_graph::{Script, Shell};
use command_rules::Config;
use guard_ports::config::Words;
use guard_ports::{Environment, Expanded, Frontend, NoWrappers, ParseFailure, WrapperExpander};
use posix_frontend::PosixFrontend;
use presentation::Catalog;

use super::{Decider, Force, Target, Verdict};

#[derive(Clone, Default)]
struct Env(BTreeMap<String, String>);

impl Environment for Env {
    fn var(&self, name: &str) -> Option<String> {
        self.0.get(name).cloned()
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

fn words() -> Said {
    Said(
        Catalog::en_us(&[command_rules::EN_US, posix_frontend::EN_US, crate::EN_US])
            .expect("the catalog"),
    )
}

fn config(yaml: &str) -> Config {
    rules_config::inspect(yaml).config.expect("a valid config")
}

const DENY_GIT: &str = "rules:\n  - id: no-git\n    message: no git\n    suggest: ask\n    match: \
                        {command: [git, push]}\n";

/// Decide `target` with the real POSIX frontend, `env` and `wrappers`.
fn decide_with(
    yaml: &str,
    target: Target<'_>,
    force: Option<Shell>,
    env: &[(&str, &str)],
    wrappers: &dyn WrapperExpander,
) -> Verdict {
    let config = config(yaml);
    let env = Env(env
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect());
    let posix = PosixFrontend::new(env.clone());
    let frontends: [&dyn Frontend; 1] = [&posix];
    let words = words();
    Decider {
        config: &config,
        force: Force(force),
        frontends: &frontends,
        wrappers,
        environment: &env,
        words: &words,
    }
    .decide(target)
}

fn decide(yaml: &str, command: &str) -> Verdict {
    decide_with(yaml, Target::Command(command), None, &[], &NoWrappers)
}

fn codes(verdict: &Verdict) -> Vec<String> {
    verdict
        .warnings
        .iter()
        .map(|w| w.code().to_string())
        .collect()
}

#[test]
fn test_a_command_no_rule_matches_is_a_clean_allow() {
    let v = decide(DENY_GIT, "ls -la");
    assert!(v.allow && !v.unanalyzed && v.denial.is_none());
    assert_eq!(
        (
            v.reason.as_str(),
            v.suggest.as_str(),
            v.parse_error.as_str()
        ),
        ("", "", "")
    );
}

#[test]
fn test_a_deny_carries_its_rules_words_and_denial() {
    let v = decide(DENY_GIT, "git push origin main");
    assert!(!v.allow && !v.unanalyzed);
    assert_eq!((v.reason.as_str(), v.suggest.as_str()), ("no git", "ask"));
    assert_eq!(v.denial.expect("a denial").rule_id, "no-git");
}

#[test]
fn test_an_empty_or_blank_command_is_allowed_unparsed() {
    for command in ["", "   \n\t"] {
        let v = decide(DENY_GIT, command);
        assert!(v.allow && !v.unanalyzed, "{command:?}");
    }
}

#[test]
fn test_the_shell_is_forced_then_the_configs_then_the_hosts_then_bash() {
    let sh = "defaults:\n  shell: sh\n";
    let at = |yaml: &str, force: Option<Shell>, env: &[(&str, &str)]| {
        decide_with(yaml, Target::Command("ls"), force, env, &NoWrappers).shell
    };
    assert_eq!(
        at(sh, Some(Shell::Zsh), &[("SHELL", "/bin/mksh")]),
        Some(Shell::Zsh)
    );
    assert_eq!(at(sh, None, &[("SHELL", "/bin/zsh")]), Some(Shell::Sh));
    assert_eq!(at("", None, &[("SHELL", "/bin/zsh")]), Some(Shell::Zsh));
    assert_eq!(at("", None, &[("SHELL", "/bin/dash")]), Some(Shell::Sh));
    assert_eq!(at("", None, &[]), Some(Shell::Bash));
}

#[test]
fn test_an_unknown_host_shell_is_parsed_as_bash_with_a_warning() {
    let v = decide_with(
        "",
        Target::Command("ls"),
        None,
        &[("SHELL", "/usr/bin/fish")],
        &NoWrappers,
    );
    assert_eq!(v.shell, Some(Shell::Bash));
    assert_eq!(codes(&v), ["guard-application-unknown-host-shell"]);
}

#[test]
fn test_no_warning_where_the_unknown_host_shell_did_not_decide() {
    let fish = [("SHELL", "/usr/bin/fish")];
    let forced = decide_with(
        "",
        Target::Command("ls"),
        Some(Shell::Sh),
        &fish,
        &NoWrappers,
    );
    let configured = decide_with(
        "defaults:\n  shell: sh\n",
        Target::Command("ls"),
        None,
        &fish,
        &NoWrappers,
    );
    let unset = decide_with("", Target::Command("ls"), None, &[], &NoWrappers);
    let known = decide_with(
        "",
        Target::Command("ls"),
        None,
        &[("SHELL", "/bin/zsh")],
        &NoWrappers,
    );
    for v in [forced, configured, unset, known] {
        assert_eq!(codes(&v), Vec::<String>::new());
    }
}

#[test]
fn test_an_unparseable_command_is_allowed_unanalyzed_by_default() {
    let v = decide(DENY_GIT, "echo \"abc");
    assert!(v.allow && v.unanalyzed);
    assert!(!v.parse_error.is_empty());
}

#[test]
fn test_an_unparseable_command_is_denied_when_the_config_says_so() {
    let v = decide("defaults:\n  on_parse_error: deny\n", "echo \"abc");
    assert!(!v.allow && v.unanalyzed);
    assert_eq!(
        v.reason,
        format!("could not analyze command ({})", v.parse_error)
    );
    assert!(v.denial.is_none());
}

#[test]
fn test_a_dialect_no_frontend_parses_is_decided_as_unparseable() {
    let v = decide_with(
        "",
        Target::Command("dir"),
        Some(Shell::Cmd),
        &[],
        &NoWrappers,
    );
    assert!(v.allow && v.unanalyzed);
    assert!(v.parse_error.contains("cmd"), "{}", v.parse_error);
    let strict = decide_with(
        "defaults:\n  on_parse_error: deny\n",
        Target::Command("dir"),
        Some(Shell::Pwsh),
        &[],
        &NoWrappers,
    );
    assert!(!strict.allow);
}

/// Wrappers that leave what they are told undone.
struct Left(Expanded);

impl WrapperExpander for Left {
    fn expand(&self, _script: &mut Script) -> Expanded {
        self.0
    }
}

const TRUNCATED: &str = "nested command-wrapper depth exceeded (possible evasion)";
const NESTED: &str = "a nested command (inside a wrapper such as bash -c/eval/cmd /c/pwsh -Command) could not be parsed";

#[test]
fn test_a_truncated_wrapper_is_denied_under_either_policy() {
    let left = Left(Expanded {
        truncated: true,
        unanalyzed: false,
    });
    for yaml in ["", "defaults:\n  on_parse_error: deny\n"] {
        let v = decide_with(yaml, Target::Command("ls"), None, &[], &left);
        assert!(!v.allow && v.unanalyzed, "{yaml:?}");
        assert_eq!(v.reason, TRUNCATED);
        assert_eq!(v.parse_error, "");
    }
}

#[test]
fn test_a_nested_command_that_did_not_parse_follows_the_policy() {
    let left = Left(Expanded {
        truncated: false,
        unanalyzed: true,
    });
    let allowed = decide_with("", Target::Command("ls"), None, &[], &left);
    assert!(allowed.allow && allowed.unanalyzed);
    assert_eq!(allowed.parse_error, NESTED);
    let denied = decide_with(
        "defaults:\n  on_parse_error: deny\n",
        Target::Command("ls"),
        None,
        &[],
        &left,
    );
    assert!(!denied.allow && denied.unanalyzed);
    assert_eq!(
        denied.reason,
        format!("could not analyze command ({NESTED})")
    );
    assert_eq!(denied.parse_error, NESTED);
}

#[test]
fn test_a_deny_found_in_what_was_salvaged_wins_and_reads_as_analyzed() {
    let left = Left(Expanded {
        truncated: false,
        unanalyzed: true,
    });
    let v = decide_with(DENY_GIT, Target::Command("git push"), None, &[], &left);
    assert!(!v.allow && !v.unanalyzed);
    assert_eq!(v.denial.expect("a denial").rule_id, "no-git");
}

/// A frontend that panics.
struct Panicking;

impl Frontend for Panicking {
    fn shells(&self) -> &[Shell] {
        &[Shell::Bash]
    }

    fn parse(&self, _shell: Shell, _source: &str) -> Result<Script, ParseFailure> {
        panic!("boom")
    }
}

fn decide_panicking(yaml: &str) -> Verdict {
    let config = config(yaml);
    let env = Env::default();
    let frontends: [&dyn Frontend; 1] = [&Panicking];
    let words = words();
    Decider {
        config: &config,
        force: Force(None),
        frontends: &frontends,
        wrappers: &NoWrappers,
        environment: &env,
        words: &words,
    }
    .decide(Target::Command("git push"))
}

#[test]
fn test_a_panic_is_never_the_decision_but_the_policys_with_a_warning() {
    let allowed = decide_panicking(DENY_GIT);
    assert!(allowed.allow && allowed.unanalyzed);
    assert!(allowed.parse_error.contains("boom"));
    assert_eq!(codes(&allowed), ["guard-application-internal-error"]);
    let denied = decide_panicking("defaults:\n  on_parse_error: deny\n");
    assert!(!denied.allow && denied.unanalyzed);
    assert!(
        denied.reason.contains("internal error: boom"),
        "{}",
        denied.reason
    );
    assert!(denied.reason.ends_with("defaults.on_parse_error is deny"));
    assert_eq!(codes(&denied), ["guard-application-internal-error"]);
}

#[test]
fn test_a_file_edit_is_decided_by_the_path_rules_with_no_shell() {
    let yaml = "path_rules:\n  - id: vendored\n    message: no\n    match: {path: ['vendor/']}\n";
    let denied = decide_with(yaml, Target::Path("vendor/a.go"), None, &[], &NoWrappers);
    assert!(!denied.allow && denied.shell.is_none());
    assert_eq!(denied.denial.expect("a denial").rule_id, "vendored");
    let allowed = decide_with(yaml, Target::Path("src/a.go"), None, &[], &NoWrappers);
    assert!(allowed.allow && allowed.shell.is_none() && !allowed.unanalyzed);
}
