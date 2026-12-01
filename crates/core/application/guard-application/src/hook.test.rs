//! `evaluate` over a fake host: what it decides, and that everything it
//! cannot decide is a denial in the host's own words.

use coded_diagnostic::Diagnostic;
use guard_ports::config::{Loaded, RulesSource, Submodules, Unloaded, Words};
use guard_ports::{
    Environment, Frontend, HookAdapter, HookOutput, HookRequest, HookResponse, HookTarget,
    NoWrappers,
};
use posix_frontend::PosixFrontend;
use presentation::Catalog;

use super::{evaluate_hook, HookCall};
use crate::Wiring;

/// A host whose payload is one line, `cmd <command>` or `path <path>` (or
/// `ungated`), whose allow is `allow` and whose denial is `deny: <message>`
/// with exit 7 (so none of the engine's own codes is assumed).
struct Host;

impl HookAdapter for Host {
    fn name(&self) -> &'static str {
        "host"
    }

    fn decode(&self, input: &[u8]) -> Result<HookRequest, Box<dyn Diagnostic>> {
        let text = String::from_utf8_lossy(input);
        let (word, rest) = text.trim().split_once(' ').unwrap_or((text.trim(), ""));
        let target = match word {
            "cmd" => HookTarget::Command(rest.to_string()),
            "path" => HookTarget::Path(rest.to_string()),
            "ungated" => HookTarget::Ungated,
            _ => return Err(Box::new(rules_config::NoConfig)),
        };
        Ok(HookRequest {
            tool: "tool".to_string(),
            target,
            shell: None,
        })
    }

    fn encode(&self, response: &HookResponse) -> HookOutput {
        if response.allow {
            return HookOutput {
                stderr: if response.unanalyzed {
                    b"unanalyzed".to_vec()
                } else {
                    Vec::new()
                },
                ..HookOutput::default()
            };
        }
        HookOutput {
            stdout: format!("deny: {}", response.message()).into_bytes(),
            exit: 7,
            ..HookOutput::default()
        }
    }
}

struct Rules(Result<Option<String>, &'static str>);

impl RulesSource for Rules {
    fn load(&self, _explicit: Option<&str>, _upgrade: bool) -> Result<Loaded, Unloaded> {
        match &self.0 {
            Ok(yaml) => Ok(Loaded {
                path: yaml.as_ref().map(|_| "/w/.ltk.yaml".to_string()),
                config: rules_config::inspect(yaml.as_deref().unwrap_or(""))
                    .config
                    .expect("a config"),
                generation: None,
                upgraded: None,
                note: yaml
                    .is_none()
                    .then(|| Box::new(rules_config::NoConfig) as Box<dyn Diagnostic>),
            }),
            Err("failed") => Err(Unloaded::Failed(Box::new(rules_config::NoConfig))),
            Err(_) => Err(Unloaded::Declined(Box::new(rules_config::NoConfig))),
        }
    }
}

struct NoModules;

impl Submodules for NoModules {
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        Ok(Vec::new())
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

const RULES: &str = "schema_version: 2
rules:
  - id: no-go-test
    match: {command: [go, test]}
    message: Run tests through just.
    suggest: just test
path_rules:
  - id: no-lock
    match: {path: ['*.lock']}
    message: Do not edit lock files.
";

fn run(rules: Rules, input: &str) -> HookOutput {
    let words = Said(
        Catalog::en_us(&[command_rules::EN_US, rules_config::EN_US, crate::EN_US])
            .expect("catalog"),
    );
    let posix = PosixFrontend::new(Env);
    let frontends: [&dyn Frontend; 1] = [&posix];
    let wiring = Wiring {
        rules: &rules,
        submodules: &NoModules,
        frontends: &frontends,
        wrappers: &NoWrappers,
        environment: &Env,
        words: &words,
        denials: None,
    };
    evaluate_hook(&Host, input.as_bytes(), HookCall::default(), &wiring)
}

fn stdout(output: &HookOutput) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8")
}

#[test]
fn test_a_command_no_rule_matches_is_allowed_in_silence() {
    let output = run(Rules(Ok(Some(RULES.to_string()))), "cmd ls -la");
    assert_eq!(output, HookOutput::default());
}

#[test]
fn test_a_command_a_rule_denies_is_denied_with_the_rules_message() {
    let output = run(Rules(Ok(Some(RULES.to_string()))), "cmd go test ./...");
    assert_eq!(output.exit, 7);
    assert_eq!(
        stdout(&output),
        "deny: Run tests through just.\n\nUse instead: just test"
    );
}

#[test]
fn test_a_file_edit_is_decided_against_the_path_rules() {
    let denied = run(Rules(Ok(Some(RULES.to_string()))), "path Cargo.lock");
    assert_eq!(denied.exit, 7);
    assert_eq!(stdout(&denied), "deny: Do not edit lock files.");
    let allowed = run(Rules(Ok(Some(RULES.to_string()))), "path src/main.rs");
    assert_eq!(allowed, HookOutput::default());
}

// A project with no config gates nothing.
#[test]
fn test_with_no_config_nothing_is_gated() {
    let output = run(Rules(Ok(None)), "cmd go test ./...");
    assert_eq!(output.exit, 0);
}

// A command that did not parse is decided by the config's own policy, and an
// allow by it says so.
#[test]
fn test_an_allow_that_could_not_analyze_the_command_says_so() {
    let output = run(Rules(Ok(Some(RULES.to_string()))), "cmd echo 'unterminated");
    assert_eq!(output.exit, 0);
    assert_eq!(output.stderr, b"unanalyzed");
}

// A call the adapter cannot read reached the hook and is denied, in the
// engine's words, with its remedy.
#[test]
fn test_an_ungated_call_is_denied_rather_than_let_through_unchecked() {
    let output = run(Rules(Ok(Some(RULES.to_string()))), "ungated");
    assert_eq!(output.exit, 7);
    let said = stdout(&output);
    assert!(
        said.starts_with("deny: ltk could not read host tool \"tool\"'s payload"),
        "{said}"
    );
    assert!(
        said.contains("denying this call rather than letting it through unchecked."),
        "{said}"
    );
    assert!(
        said.contains(
            "fix: add \"tool\" to the engine's gated tools and re-run 'ltk manage install'"
        ),
        "{said}"
    );
}

// Nothing that goes wrong is an allow: a payload the adapter cannot decode, a
// config that cannot be read or that is invalid, each a denial.
#[test]
fn test_every_failure_to_decide_is_a_denial() {
    for (rules, input) in [
        (Rules(Ok(Some(RULES.to_string()))), "garbage"),
        (Rules(Err("failed")), "cmd ls"),
        (Rules(Err("declined")), "cmd ls"),
        (Rules(Err("failed")), "path a"),
    ] {
        let output = run(rules, input);
        assert_eq!(output.exit, 7, "{input}");
        assert!(stdout(&output).starts_with("deny: "), "{input}");
    }
}
