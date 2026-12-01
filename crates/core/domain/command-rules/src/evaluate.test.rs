//! Deciding, Go's `Evaluate` and `EvaluatePath` tests ported one for one
//! (rules_test.go, order_test.go, backgrounded_test.go, unless_test.go,
//! catchall_test.go, mode_test.go, nilconfig_test.go, redirect_test.go,
//! regex_test.go, pattern_language_test.go, match_kinds_test.go,
//! path_test.go), over hand-built command graphs; then every decision Go
//! made of fixtures/matcher.json's cases (fixtures/go/decisions.jsonl,
//! from Go's own rules package by scripts/go-ltk-fixtures.sh).
//!
//! What Go tests that cannot be written here: a nil config or script (no
//! such value), and a confirm rule with no window decided as firm (such a
//! rule is refused when the config is read, so `Mode::Confirm` always
//! carries its window).

use command_graph::{Connector, Job, Pipeline, Redirect, Script, Shell, SimpleCommand};

use super::{Decision, Denial};
use crate::testing::{command, deny_rule, of, one, read, script_of_json, valid};
use crate::{Config, Confirm};

/// Go's sampleYAML.
const SAMPLE: &str = r#"
rules:
  - id: go-test-to-just
    match: { command: [go, test] }
    action: deny
    message: "Use just test."
    suggest: "just test"
  - id: no-docker-build
    match: { command: [docker], args_any: [build, buildx] }
    message: "Builds go through CI."
  - id: no-shell-wrapper
    match: { command: [sh], args_all: [-c] }
    message: "No sh -c."
"#;

fn denial(decision: Decision) -> Option<Denial> {
    match decision {
        Decision::Allow => None,
        Decision::Deny(denial) => Some(denial),
    }
}

/// The id of the rule that denies `argv` under `shell`, if one does.
fn denied_by(config: &Config, shell: Shell, argv: &[&str]) -> Option<String> {
    denial(config.evaluate(&one(shell, argv))).map(|d| d.rule_id)
}

fn denied(config: &Config, shell: Shell, argv: &[&str]) -> bool {
    denied_by(config, shell, argv).is_some()
}

fn bash(config: &Config, argv: &[&str]) -> bool {
    denied(config, Shell::Bash, argv)
}

fn background(argv: &[&str]) -> Script {
    let mut c = command(argv);
    c.job = Job::Background;
    of(Shell::Bash, vec![c])
}

#[test]
fn test_a_deny_carries_its_rule() {
    let config = valid(SAMPLE);
    let decision = config.evaluate(&one(Shell::Bash, &["go", "test", "./..."]));
    assert_eq!(
        decision,
        Decision::Deny(Denial {
            rule_id: "go-test-to-just".to_string(),
            reason: "Use just test.".to_string(),
            suggest: "just test".to_string(),
            confirm: None,
        })
    );
}

#[test]
fn test_no_matching_rule_allows() {
    let config = valid(SAMPLE);
    assert_eq!(
        config.evaluate(&one(Shell::Bash, &["go", "build", "./..."])),
        Decision::Allow
    );
}

#[test]
fn test_the_default_action_is_deny() {
    assert!(bash(&valid(SAMPLE), &["docker", "build", "."]));
}

#[test]
fn test_the_program_matches_by_its_basename() {
    assert!(bash(&valid(SAMPLE), &["/usr/local/go/bin/go", "test"]));
}

#[test]
fn test_another_subcommand_is_not_gated() {
    assert!(!bash(&valid(SAMPLE), &["go", "vet"]));
}

#[test]
fn test_a_nested_command_is_decided_too() {
    let mut echo = command(&["echo"]);
    echo.nested = vec![one(Shell::Bash, &["go", "test"])];
    let script = of(Shell::Bash, vec![echo]);
    assert!(denial(valid(SAMPLE).evaluate(&script)).is_some());
}

#[test]
fn test_shells_restrict_a_rule() {
    let config = valid("rules:\n  - id: cmd-only\n    match: { command: [foo], shells: [cmd] }\n    message: \"no foo on cmd\"\n");
    assert!(!denied(&config, Shell::Bash, &["foo"]));
    assert!(denied(&config, Shell::Cmd, &["foo"]));
}

#[test]
fn test_command_pattern_forms() {
    let config = valid(SAMPLE);
    assert!(bash(&config, &["go", "test", "-run", "X", "./..."]));
    assert_eq!(
        denied_by(&config, Shell::Bash, &["sh", "-c", "rm -rf /"]).as_deref(),
        Some("no-shell-wrapper")
    );
    assert!(!bash(&config, &["sh", "-e", "script"]));
    assert!(bash(&config, &["docker", "buildx", "build", "."]));
    assert!(!bash(&config, &["go"]));
}

#[test]
fn test_options_match_in_any_order() {
    let config = valid("rules:\n  - id: force-push\n    match: { command: [git, push], args_all: [--force, --no-verify] }\n    message: x\n");
    for argv in [
        &["git", "push", "--force", "--no-verify"][..],
        &["git", "push", "--no-verify", "--force"],
        &["git", "push", "origin", "--no-verify", "main", "--force"],
    ] {
        assert!(bash(&config, argv), "{argv:?}");
    }
    assert!(!bash(&config, &["git", "push", "--force"]));
    assert!(!bash(&config, &["git", "stash", "--force", "--no-verify"]));
}

#[test]
fn test_options_take_no_operand_position() {
    assert!(bash(&valid(SAMPLE), &["go", "--mod=mod", "test", "./..."]));
}

#[test]
fn test_a_value_option_before_the_subcommand_does_not_evade() {
    let git = valid("rules:\n  - id: no-force-push\n    match: { command: [git, push], args_all: [--force] }\n    message: x\n");
    for argv in [
        &["git", "-C", "/repo", "push", "--force"][..],
        &["git", "-c", "k=v", "push", "--force"],
        &["git", "push", "-C", "/repo", "--force"],
    ] {
        assert!(bash(&git, argv), "{argv:?}");
    }
    let docker = valid(
        "rules:\n  - id: no-build\n    match: { command: [docker, build] }\n    message: x\n",
    );
    assert!(bash(
        &docker,
        &["docker", "--context", "prod", "build", "."]
    ));
}

#[test]
fn test_a_subsequence_keeps_its_order() {
    let config =
        valid("rules:\n  - id: r\n    match: { command: [git, stash, push] }\n    message: x\n");
    assert!(bash(&config, &["git", "stash", "push"]));
    assert!(bash(&config, &["git", "-C", "/r", "stash", "push"]));
    assert!(!bash(&config, &["git", "push", "stash"]));
}

#[test]
fn test_a_slash_is_an_option_under_cmd_only() {
    let config = valid(&deny_rule("{ command: [cmd], args_all: ['/c'] }"));
    assert!(denied(&config, Shell::Cmd, &["cmd.exe", "/s", "/c", "dir"]));
    let operand = valid(&deny_rule("{ command: [tool, '/x'] }"));
    assert!(denied(&operand, Shell::Bash, &["tool", "/x"]));
    assert!(!denied(&operand, Shell::Cmd, &["tool", "/x"]));
}

#[test]
fn test_a_bare_command_matches_any_invocation_of_it() {
    let config = valid("rules:\n  - id: no-go\n    match: { command: [go] }\n    message: x\n");
    for argv in [&["go"][..], &["go", "build"], &["go", "test", "./..."]] {
        assert!(bash(&config, argv), "{argv:?}");
    }
    assert!(!bash(&config, &["gofmt", "-w", "."]));
}

#[test]
fn test_an_allow_cannot_be_smuggled_past_a_deny() {
    let config = valid(
        r#"
rules:
  - id: allow-git-status
    match: { command: [git, status] }
    action: allow
  - id: no-force-commit
    match: { command: [git, commit], args_all: [--no-verify] }
    action: deny
    message: "no --no-verify commits"
"#,
    );
    assert_eq!(
        denied_by(
            &config,
            Shell::Bash,
            &["git", "commit", "-m", "status", "--no-verify"]
        )
        .as_deref(),
        Some("no-force-commit")
    );
    // Without the allow, the deny alone catches it.
    let deny_only = valid("rules:\n  - id: no-force-commit\n    match: { command: [git, commit], args_all: [--no-verify] }\n    action: deny\n    message: \"no --no-verify commits\"\n");
    assert!(bash(
        &deny_only,
        &["git", "commit", "-m", "status", "--no-verify"]
    ));
}

#[test]
fn test_an_allow_still_matches_positionally() {
    let config = valid(
        r#"
rules:
  - id: allow-git-status
    match: { command: [git, status] }
    action: allow
  - id: deny-git
    match: { command: [git] }
    action: deny
    message: "git is denied by default"
"#,
    );
    assert!(!bash(&config, &["git", "status"]));
}

#[test]
fn test_a_deny_is_still_a_subsequence() {
    let config = valid(
        "rules:\n  - id: no-push\n    match: { command: [git, push] }\n    action: deny\n    message: x\n",
    );
    assert!(bash(&config, &["git", "-C", "/repo", "push"]));
}

#[test]
fn test_a_positional_allow_does_not_tolerate_a_leading_value_option() {
    let config = valid(
        r#"
rules:
  - id: allow-docker-build-positional
    match: { command: [docker, build] }
    action: allow
  - id: deny-docker
    match: { command: [docker] }
    action: deny
    message: "docker is denied by default"
"#,
    );
    assert!(bash(&config, &["docker", "--context", "prod", "build"]));
}

#[test]
fn test_a_nested_command_is_matched_in_its_own_dialect() {
    let config = valid("rules:\n  - id: no-del-in-cmd\n    match: { command: [del], shells: [cmd] }\n    message: \"no del\"\n");
    let mut cmd_exe = command(&["cmd.exe", "/c", "del", "/f", "important-file"]);
    cmd_exe.nested = vec![one(Shell::Cmd, &["del", "/f", "important-file"])];
    let top = of(Shell::Bash, vec![cmd_exe]);
    assert!(denial(config.evaluate(&top)).is_some());
}

#[test]
fn test_a_windows_absolute_program_is_its_basename() {
    let config = valid("rules:\n  - id: no-cmd-del\n    match: { command: [cmd, del], args_all: ['/c'], shells: [cmd] }\n    message: \"no del via cmd\"\n");
    assert!(denied(
        &config,
        Shell::Cmd,
        &[r"C:\Windows\System32\cmd.exe", "/c", "del", "/f", "x"]
    ));
}

#[test]
fn test_a_shell_programs_flags_are_its_own_dialects() {
    let config = valid("rules:\n  - id: no-posix-dash-r\n    match: { command: [pwsh], args_any: [\"-R\"] }\n    message: \"false match\"\n");
    assert!(!bash(&config, &["pwsh", "-Recurse", "-Force", "build"]));
}

// order_test.go

/// Go's twoDenyRules.
const TWO_DENIES: &str = r#"
rules:
  - id: first
    match: { command: [rm] }
    action: deny
    message: no rm
  - id: second
    match: { command: [git, push], args_all: [--force] }
    action: deny
    message: no force push
"#;

#[test]
fn test_command_order_dominates_rule_order() {
    let config = valid(TWO_DENIES);
    let pipelines = |first: &[&str], second: &[&str]| Script {
        shell: Shell::Bash,
        pipelines: vec![
            Pipeline {
                connector: Connector::First,
                commands: vec![command(first)],
            },
            Pipeline {
                connector: Connector::And,
                commands: vec![command(second)],
            },
        ],
    };
    let force_first = pipelines(&["git", "push", "--force"], &["rm", "x"]);
    assert_eq!(
        denial(config.evaluate(&force_first)).map(|d| d.rule_id),
        Some("second".to_string())
    );
    let rm_first = pipelines(&["rm", "x"], &["git", "push", "--force"]);
    assert_eq!(
        denial(config.evaluate(&rm_first)).map(|d| d.rule_id),
        Some("first".to_string())
    );
}

#[test]
fn test_rule_order_decides_within_one_command() {
    let config = valid(
        r#"
rules:
  - id: allow-status
    match: { command: [git, status] }
    action: allow
  - id: deny-git
    match: { command: [git] }
    action: deny
    message: no git
"#,
    );
    assert!(!bash(&config, &["git", "status"]));
    assert!(bash(&config, &["git", "push"]));
}

#[test]
fn test_an_allow_clears_only_its_own_command() {
    let config = valid(
        r#"
rules:
  - id: allow-status
    match: { command: [git, status] }
    action: allow
  - id: deny-git
    match: { command: [git] }
    action: deny
    message: no git
"#,
    );
    let script = of(
        Shell::Bash,
        vec![command(&["git", "status"]), command(&["git", "push"])],
    );
    assert_eq!(
        denial(config.evaluate(&script)).map(|d| d.rule_id),
        Some("deny-git".to_string())
    );
}

// backgrounded_test.go

/// Go's backgroundedYAML.
const BACKGROUNDED: &str = r#"
rules:
  - id: background-via-harness
    match: { backgrounded: true }
    message: "detached jobs fire no completion notification"
    suggest: "run the same command with run_in_background: true"
"#;

#[test]
fn test_backgrounded_matches_a_trailing_ampersand() {
    let decision = valid(BACKGROUNDED).evaluate(&background(&["just", "test-acceptance"]));
    assert_eq!(
        denial(decision).map(|d| d.rule_id),
        Some("background-via-harness".to_string())
    );
}

#[test]
fn test_backgrounded_matches_the_detach_programs() {
    let config = valid(BACKGROUNDED);
    for argv in [
        &["nohup", "just", "test"][..],
        &["setsid", "just", "test"],
        &["disown"],
    ] {
        assert!(bash(&config, argv), "{argv:?}");
    }
}

#[test]
fn test_backgrounded_does_not_match_a_foreground_command() {
    let config = valid(BACKGROUNDED);
    assert!(!bash(&config, &["just", "test"]));
}

#[test]
fn test_backgrounded_false_is_no_constraint() {
    let config = valid(
        r#"
rules:
  - id: no-op-rule
    match: { command: [go, test], backgrounded: false }
    message: "should behave exactly like backgrounded absent"
"#,
    );
    assert!(bash(&config, &["go", "test"]));
    assert!(denial(config.evaluate(&background(&["go", "test"]))).is_some());
}

#[test]
fn test_backgrounded_allows_a_script_with_no_commands() {
    let empty = Script {
        shell: Shell::Bash,
        pipelines: Vec::new(),
    };
    assert_eq!(valid(BACKGROUNDED).evaluate(&empty), Decision::Allow);
}

// match_kinds_test.go

#[test]
fn test_each_evaluator_ignores_the_other_kind() {
    let config = valid(
        r#"
path_rules:
  - id: path-rule
    match: { path: [VERSION] }
    action: deny
    message: no hand edits
rules:
  - id: command-rule
    match: { command: [git, push], args_all: [--force] }
    action: deny
    message: no force push
"#,
    );
    assert_eq!(
        denied_by(&config, Shell::Bash, &["git", "push", "--force"]).as_deref(),
        Some("command-rule")
    );
    assert_eq!(
        denial(config.evaluate_path("/proj/VERSION")).map(|d| d.rule_id),
        Some("path-rule".to_string())
    );
    assert!(!bash(&config, &["VERSION"]));
    assert_eq!(config.evaluate_path("/proj/git"), Decision::Allow);
}

// unless_test.go

#[test]
fn test_unless_carves_out_exceptions() {
    let config = valid(&deny_rule(
        "{ command: [git, tag], unless: ['--list', '-l', '-n'] }",
    ));
    for argv in [&["git", "tag", "v1.2.3"][..], &["git", "tag"]] {
        assert!(bash(&config, argv), "{argv:?}");
    }
    for argv in [
        &["git", "tag", "--list"][..],
        &["git", "tag", "-l", "v1.*"],
        &["git", "tag", "-n", "--list"],
    ] {
        assert!(!bash(&config, argv), "{argv:?}");
    }
}

#[test]
fn test_unless_sees_bundled_flags() {
    let config = valid(&deny_rule(
        "{ command: [rm], args_all: ['-r'], unless: ['-i'] }",
    ));
    assert!(!bash(&config, &["rm", "-ri", "dir"]));
    assert!(bash(&config, &["rm", "-rf", "dir"]));
}

/// Go pins this as a known, accepted limitation: `unless` is blind to
/// which option a token is the value of.
#[test]
fn test_unless_is_position_blind_to_option_values() {
    let config = valid(&deny_rule(
        "{ command: [git, clean], unless: ['-n|--dry-run'] }",
    ));
    assert!(!bash(&config, &["git", "clean", "-fdx", "-e", "--dry-run"]));
    assert!(bash(&config, &["git", "clean", "-fdx"]));
}

#[test]
fn test_unless_exempts_a_shape() {
    let config = valid(&deny_rule("{ command: [go, install], unless: ['.+@.+'] }"));
    for argv in [
        &["go", "install", "golang.org/x/tools/gopls@v0.23.0"][..],
        &["go", "install", "golang.org/x/tools/gopls@latest"],
        &["go", "install", "example.com/deep/nested/path/tool@v1.2.3"],
    ] {
        assert!(!bash(&config, argv), "{argv:?}");
    }
    for argv in [
        &["go", "install", "./cmd/ctxloom"][..],
        &["go", "install"],
        &["go", "install", "@v1"],
    ] {
        assert!(bash(&config, argv), "{argv:?}");
    }
}

// catchall_test.go

#[test]
fn test_a_shells_only_rule_denies_every_command_of_its_dialect() {
    let config = valid(&deny_rule("{ shells: [bash] }"));
    assert!(denied(&config, Shell::Bash, &["ls"]));
    assert!(!denied(&config, Shell::Zsh, &["ls"]));
}

#[test]
fn test_an_unless_only_rule_denies_all_but_its_exceptions() {
    let config = valid(&deny_rule("{ unless: [--help] }"));
    assert!(bash(&config, &["ls"]));
    assert!(!bash(&config, &["ls", "--help"]));
}

// mode_test.go

#[test]
fn test_a_disabled_rule_never_fires() {
    let rule = |mode: &str| {
        valid(&format!(
            "defaults: {{ repeat_window_seconds: 30 }}\nrules:\n  - id: no-go-test\n    match: {{ command: [go, test] }}\n    message: use just test\n{mode}"
        ))
    };
    for (mode, fires) in [
        ("", true),
        ("    mode: enable\n", true),
        ("    mode: confirm\n", true),
        ("    mode: disable\n", false),
    ] {
        assert_eq!(bash(&rule(mode), &["go", "test"]), fires, "{mode:?}");
    }
}

#[test]
fn test_a_denial_carries_its_rules_confirm_window_and_delay() {
    let decide = |defaults: &str, rule: &str| {
        let config = valid(&format!(
            "defaults: {{ {defaults} }}\nrules:\n  - id: r\n    match: {{ command: [go] }}\n    message: m\n{rule}"
        ));
        denial(config.evaluate(&one(Shell::Bash, &["go"])))
            .expect("denied")
            .confirm
    };
    let confirm = |window_seconds, delay_seconds| {
        Some(Confirm {
            window_seconds,
            delay_seconds,
        })
    };
    for (defaults, rule, want) in [
        ("repeat_window_seconds: 30", "    mode: enable\n", None),
        ("repeat_window_seconds: 30", "", None),
        (
            "repeat_window_seconds: 30",
            "    mode: confirm\n",
            confirm(30, 0),
        ),
        (
            "repeat_window_seconds: 30",
            "    mode: confirm\n    window_seconds: 5\n",
            confirm(5, 0),
        ),
        (
            "repeat_window_seconds: 30",
            "    mode: confirm\n    delay_seconds: 10\n",
            confirm(30, 10),
        ),
        (
            "repeat_window_seconds: 30, repeat_delay_seconds: 10",
            "    mode: confirm\n",
            confirm(30, 10),
        ),
        (
            "repeat_window_seconds: 30, repeat_delay_seconds: 10",
            "    mode: confirm\n    delay_seconds: 5\n",
            confirm(30, 5),
        ),
        (
            "repeat_window_seconds: 30",
            "    mode: enable\n    delay_seconds: 10\n",
            None,
        ),
    ] {
        assert_eq!(decide(defaults, rule), want, "{defaults} / {rule:?}");
    }
}

// nilconfig_test.go: the empty config, as Go's nil one, decides allow.

#[test]
fn test_the_empty_config_allows_everything() {
    let empty = Config::empty();
    assert_eq!(
        empty.evaluate(&one(Shell::Bash, &["rm", "-rf", "/"])),
        Decision::Allow
    );
    assert_eq!(empty.evaluate_path("/proj/VERSION"), Decision::Allow);
}

// redirect_test.go: characterized gaps, as Go pins them.

#[test]
fn test_a_bare_redirect_is_matched_by_no_rule() {
    let bare = SimpleCommand {
        redirects: vec![Redirect {
            op: ">".to_string(),
            target: "/etc/passwd".to_string(),
        }],
        ..SimpleCommand::default()
    };
    let script = of(Shell::Bash, vec![bare]);
    let command_rule =
        valid("rules:\n  - id: x\n    match: { command: [\"/etc/passwd\"] }\n    message: m\n");
    assert_eq!(command_rule.evaluate(&script), Decision::Allow);
    let path_rule =
        valid("path_rules:\n  - id: y\n    match: { path: [\"/etc/passwd\"] }\n    message: m\n");
    assert_eq!(path_rule.evaluate(&script), Decision::Allow);
}

#[test]
fn test_a_path_rule_does_not_cover_the_shell_redirect_route() {
    let config = valid("path_rules:\n  - id: y\n    match: { path: [VERSION] }\n    message: hand-editing VERSION is not allowed\n");
    assert!(denial(config.evaluate_path("/proj/VERSION")).is_some());
    let mut echo = command(&["echo", "9"]);
    echo.redirects = vec![Redirect {
        op: ">".to_string(),
        target: "VERSION".to_string(),
    }];
    assert_eq!(
        config.evaluate(&of(Shell::Bash, vec![echo])),
        Decision::Allow
    );
}

// regex_test.go

#[test]
fn test_a_pattern_is_anchored_to_the_whole_element() {
    let config = valid(&deny_rule("{ command: [git, push] }"));
    for argv in [
        &["git", "pushx"][..],
        &["git", "xpush"],
        &["gitx", "push"],
        &["xgit", "push"],
    ] {
        assert!(!bash(&config, argv), "{argv:?}");
    }
    assert!(bash(&config, &["git", "push"]));
}

#[test]
fn test_an_alternation_is_wrapped_before_anchoring() {
    let config = valid(&deny_rule("{ command: [git, 'push|fetch'] }"));
    for op in ["push", "fetch"] {
        assert!(bash(&config, &["git", op]), "{op}");
    }
    for op in ["pushfetch", "pushx", "xfetch"] {
        assert!(!bash(&config, &["git", op]), "{op}");
    }
}

#[test]
fn test_args_patterns_match_option_values_and_case() {
    let config = valid(&deny_rule(
        "{ command: [docker, system, prune], unless: ['--filter(=.*)?'] }",
    ));
    assert!(!bash(
        &config,
        &["docker", "system", "prune", "--filter=until=1h"]
    ));
    assert!(bash(&config, &["docker", "system", "prune", "--filterx"]));
    let ci = valid(&deny_rule(
        "{ command: [git, config, '(?i)user\\.name', '.*'] }",
    ));
    assert!(bash(&ci, &["git", "config", "User.Name", "Bob"]));
    assert!(!bash(&ci, &["git", "config", "userXname", "Bob"]));
}

#[test]
fn test_a_trailing_dot_star_needs_an_operand_even_an_empty_one() {
    let config = valid(&deny_rule(
        "{ command: [git, config, 'user\\.name', '.*'] }",
    ));
    assert!(!bash(&config, &["git", "config", "user.name"]));
    assert!(bash(&config, &["git", "config", "user.name", ""]));
    assert!(!bash(&config, &["git", "-c", "k=v", "config", "user.name"]));
}

#[test]
fn test_exact_forbids_trailing_operands_and_options() {
    let config = valid(
        r#"
rules:
  - id: read
    match: { command: [git, config, 'user\.name'], align: exact }
    action: allow
  - id: deny-config
    match: { command: [git, config] }
    message: m
"#,
    );
    assert!(!bash(&config, &["git", "config", "user.name"]));
    for argv in [
        &["git", "config", "user.name", "Bob"][..],
        &["git", "config", "--unset", "user.name"],
        &["git", "config", "user.name", "--add"],
    ] {
        assert!(bash(&config, argv), "{argv:?}");
    }
}

#[test]
fn test_a_prefix_allow_anchors_at_the_first_operand() {
    let config = valid(
        r#"
rules:
  - id: ok
    match: { command: [git, 'status|log'] }
    action: allow
  - id: no-git
    match: { command: [git] }
    message: m
"#,
    );
    assert!(!bash(&config, &["git", "status", "-s"]));
    assert!(bash(&config, &["git", "commit", "-m", "status"]));
}

#[test]
fn test_the_program_is_normalised_under_cmd_and_pwsh() {
    let config = valid(&deny_rule("{ command: [git, push] }"));
    for shell in [Shell::Cmd, Shell::Pwsh] {
        for program in ["GIT.EXE", "Git", r"C:\Program Files\Git\bin\git.exe"] {
            assert!(
                denied(&config, shell, &[program, "push"]),
                "{program} {shell}"
            );
        }
    }
    assert!(!bash(&config, &["GIT", "push"]));
    assert!(!bash(&config, &["git.exe", "push"]));
}

/// Go lowers a Windows program name with strings.ToLower, whose simple
/// mapping makes the dotted capital I a plain i.
#[test]
fn test_a_windows_program_is_lowered_as_go_lowers_it() {
    let config = valid(&deny_rule("{ command: [git, push] }"));
    assert!(denied(&config, Shell::Cmd, &["G\u{130}T.EXE", "push"]));
    assert!(!bash(&config, &["G\u{130}T", "push"]));
}

#[test]
fn test_path_rules_live_under_their_own_key() {
    let config = valid(
        r#"
rules:
  - id: no-force
    match: { command: [git, push], args_any: ['--force|-f'] }
    message: m
path_rules:
  - id: no-version
    match: { path: [VERSION] }
    message: m
"#,
    );
    assert_eq!(
        denial(config.evaluate_path("/p/VERSION")).map(|d| d.rule_id),
        Some("no-version".to_string())
    );
    assert!(bash(&config, &["git", "push", "-f"]));
}

// pattern_language_test.go

#[test]
fn test_an_escaped_metacharacter_matches_literally() {
    let config = valid(&deny_rule("{ command: [rm, '\\*'] }"));
    assert!(bash(&config, &["rm", "*"]));
    assert!(!bash(&config, &["rm", "notes.txt"]));
}

#[test]
fn test_a_command_pattern_is_a_regex_not_a_glob() {
    let config = valid(&deny_rule("{ command: [git, 'push*'] }"));
    assert!(bash(&config, &["git", "pus"]));
    assert!(!bash(&config, &["git", "push-x"]));
}

#[test]
fn test_a_path_pattern_is_a_glob() {
    let config =
        valid("path_rules:\n  - id: x\n    match: { path: [\"*.lock\"] }\n    message: m\n");
    assert!(denial(config.evaluate_path("/proj/a/b/go.lock")).is_some());
}

// path_test.go

fn path_rule(id: &str, message: &str, patterns: &[&str]) -> Config {
    let patterns: Vec<String> = patterns.iter().map(|p| go_text::quote(p)).collect();
    valid(&format!(
        "path_rules:\n  - id: {id}\n    match: {{ path: [{}] }}\n    message: {}\n",
        patterns.join(", "),
        go_text::quote(message)
    ))
}

fn edit_denied(config: &Config, path: &str) -> bool {
    denial(config.evaluate_path(path)).is_some()
}

#[test]
fn test_a_path_rule_blocks_edits_to_its_files() {
    let config = path_rule("no-hand-edit-version", "bump via versionator", &["VERSION"]);
    for path in ["VERSION", "/proj/VERSION", "sub/dir/VERSION"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    for path in ["VERSION.md", "src/version.go", "README.md", "", "  \t"] {
        assert!(!edit_denied(&config, path), "{path:?}");
    }
}

#[test]
fn test_a_path_glob_matches_the_basename_or_the_whole_path() {
    let config = path_rule("no-lockfiles", "generated", &["*.lock", "dist/*"]);
    for path in ["go.lock", "a/b/c.lock", "dist/ltk"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    for path in ["lockfile", "src/dist.go", "dist/sub/x"] {
        assert!(!edit_denied(&config, path), "{path}");
    }
}

#[test]
fn test_a_path_rule_carries_mode_and_suggest() {
    let config = valid("defaults: { repeat_window_seconds: 30 }\npath_rules:\n  - id: confirmable\n    mode: confirm\n    suggest: just bump\n    match: { path: [VERSION] }\n");
    assert_eq!(
        config.evaluate_path("VERSION"),
        Decision::Deny(Denial {
            rule_id: "confirmable".to_string(),
            reason: String::new(),
            suggest: "just bump".to_string(),
            confirm: Some(Confirm {
                window_seconds: 30,
                delay_seconds: 0
            }),
        })
    );
    let disabled =
        valid("path_rules:\n  - id: off\n    mode: disable\n    match: { path: [VERSION] }\n");
    assert_eq!(disabled.evaluate_path("VERSION"), Decision::Allow);
}

#[test]
fn test_a_trailing_slash_is_a_whole_subtree() {
    let config = path_rule(
        "no-vendor-edits",
        "vendored code is generated",
        &["vendor/"],
    );
    for path in ["vendor/x", "vendor/a/b/c.go", "/abs/proj/vendor/a/b"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    for path in ["vendors/x", "src/vendor.go", "/abs/vendor.txt"] {
        assert!(!edit_denied(&config, path), "{path}");
    }
}

#[test]
fn test_a_subtree_is_bounded_on_slashes() {
    let config = path_rule("ab", "no", &["a/b/"]);
    for path in ["x/a/b/y", "x/a/b/c/y", "a/b/y"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    for path in ["x/ab/y", "a/bx/y", "xa/b/y"] {
        assert!(!edit_denied(&config, path), "{path}");
    }
}

#[test]
fn test_a_doublestar_spans_directories() {
    let config = path_rule("no-generated-go", "generated", &["src/**/*.go"]);
    for path in ["src/a.go", "src/a/b/c.go", "/abs/proj/src/deep/x.go"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    for path in ["src/a.txt", "other/a.go", "src.go"] {
        assert!(!edit_denied(&config, path), "{path}");
    }
}

#[test]
fn test_backslashes_are_separators_in_an_edited_path() {
    let config = path_rule("no-lockfiles", "generated", &["dist/*", "VERSION"]);
    for path in [r"C:\proj\VERSION", r"dist\x", r"C:\proj\dist\x"] {
        assert!(edit_denied(&config, path), "{path}");
    }
    assert!(!edit_denied(&config, r"dist\x\y"));
}

#[test]
fn test_the_first_matching_path_rule_decides() {
    let config = valid(
        r#"
path_rules:
  - id: keep
    action: allow
    match: { path: ["vendor/keep/"] }
  - id: vendored
    match: { path: ["vendor/"] }
    message: vendored
"#,
    );
    assert_eq!(config.evaluate_path("vendor/keep/x"), Decision::Allow);
    assert_eq!(
        denial(config.evaluate_path("vendor/other/x")).map(|d| d.rule_id),
        Some("vendored".to_string())
    );
}

#[test]
fn test_an_unexpanded_sentinel_matches_nothing() {
    let config = path_rule("subs", "pinned", &["@submodules"]);
    assert!(!edit_denied(&config, "anything/at/all.go"));
    assert!(!edit_denied(&config, "@submodules"));
}

// Every decision Go made of fixtures/matcher.json's cases.

#[derive(serde::Deserialize)]
struct Cases {
    argvs: Vec<Vec<String>>,
    shells: Vec<String>,
    scripts: Vec<serde_json::Value>,
    paths: Vec<String>,
}

#[derive(serde::Deserialize)]
struct GoDecisions {
    config: String,
    source: String,
    yaml: String,
    rules: std::collections::BTreeMap<String, GoDenial>,
    commands: Vec<Option<String>>,
    paths: Vec<Option<String>>,
}

#[derive(serde::Deserialize)]
struct GoDenial {
    reason: String,
    suggest: String,
    confirmable: bool,
    window_seconds: i64,
    delay_seconds: i64,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("../fixtures/matcher.json")).expect("fixtures/matcher.json")
}

/// The command cases in Go's order: each argv as one command under each
/// shell, then under bash in the background; then the written scripts.
fn command_scripts(cases: &Cases) -> Vec<Script> {
    let mut scripts = Vec::new();
    for argv in &cases.argvs {
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        for shell in &cases.shells {
            scripts.push(one(shell.parse().expect("a shell"), &argv));
        }
        scripts.push(background(&argv));
    }
    scripts.extend(cases.scripts.iter().map(script_of_json));
    scripts
}

/// Go's decision, as the Rust one is written.
fn go_decision(go: &GoDecisions, id: &Option<String>) -> Decision {
    let Some(id) = id else {
        return Decision::Allow;
    };
    let rule = &go.rules[id];
    Decision::Deny(Denial {
        rule_id: id.clone(),
        reason: rule.reason.clone(),
        suggest: rule.suggest.clone(),
        confirm: rule.confirmable.then_some(Confirm {
            window_seconds: rule.window_seconds,
            delay_seconds: rule.delay_seconds,
        }),
    })
}

/// The config cases fixtures/divergences.yaml lists.
fn divergent_configs() -> Vec<String> {
    let doc = serde_saphyr::from_str::<serde_json::Value>(include_str!(
        "../../../../../fixtures/divergences.yaml"
    ))
    .expect("fixtures/divergences.yaml parses");
    doc.get("divergences")
        .and_then(|v| v.as_array().map(Vec::as_slice))
        .unwrap_or_default()
        .iter()
        .flat_map(|entry| {
            entry
                .get("configs")
                .and_then(|v| v.as_array().map(Vec::as_slice))
                .unwrap_or_default()
        })
        .map(|name| name.as_str().expect("a case name").to_string())
        .collect()
}

#[test]
fn test_every_decision_is_gos() {
    let cases = cases();
    let scripts = command_scripts(&cases);
    let divergent = divergent_configs();
    let mut decided = 0;
    let mut differ = Vec::new();
    for line in include_str!("../fixtures/go/decisions.jsonl").lines() {
        let go: GoDecisions = serde_json::from_str(line).expect("a recorded decision");
        assert_eq!(go.commands.len(), scripts.len(), "{}", go.config);
        assert_eq!(go.paths.len(), cases.paths.len(), "{}", go.config);
        let config = match read(&go.yaml) {
            Ok(config) => config,
            // A config Go reads and Rust refuses is a listed divergence of
            // the config reader's (its own tests hold that).
            Err(e) => {
                assert!(
                    go.source == "configs" && divergent.contains(&go.config),
                    "{}: Go reads it, Rust refuses it: {e}",
                    go.config
                );
                continue;
            }
        };
        for (i, (script, id)) in scripts.iter().zip(&go.commands).enumerate() {
            let rust = config.evaluate(script);
            if rust != go_decision(&go, id) {
                differ.push(format!(
                    "{} command {i}: {script:?}: Rust {rust:?}, Go {id:?}",
                    go.config
                ));
            }
            decided += 1;
        }
        for (path, id) in cases.paths.iter().zip(&go.paths) {
            let rust = config.evaluate_path(path);
            if rust != go_decision(&go, id) {
                differ.push(format!(
                    "{} path {path:?}: Rust {rust:?}, Go {id:?}",
                    go.config
                ));
            }
            decided += 1;
        }
    }
    assert!(decided > 50_000, "{decided} decisions");
    assert_eq!(
        differ,
        Vec::<String>::new(),
        "{} of {decided} differ",
        differ.len()
    );
}
