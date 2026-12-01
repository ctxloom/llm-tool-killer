//! `ltk evaluate` as a command: its words and help as Go's, and its exits:
//! 0 in every decision, and the one error, a decision that cannot be
//! written to stdout (the host never sees the deny), is exit 1, where a
//! diagnostic that cannot be written to stderr never changes the exit.

use std::io::Write;

use coded_diagnostic::Diagnostic;
use guard_ports::{Denied, HookEngine, HookInput, Request};

use crate::{Context, Stdout, Wiring};

struct Wire;

impl HookEngine for Wire {
    fn name(&self) -> &str {
        "claude-code"
    }

    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        Ok(Request {
            tool_name: "Bash".to_string(),
            command: String::from_utf8_lossy(input).into_owned(),
            ..Request::default()
        })
    }

    fn deny(&self, reason: &str) -> Denied {
        Denied {
            stdout: format!("DENY:{reason}").into_bytes(),
            ..Denied::default()
        }
    }
}

struct Canned(Vec<u8>);

impl HookInput for Canned {
    fn read(&self) -> std::io::Result<Vec<u8>> {
        Ok(self.0.clone())
    }
}

struct Broken;

impl Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "broken pipe",
        ))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn context() -> Context {
    Context {
        program: "ltk",
        version: "0.1.0",
        lock_protocol: 2,
        stdout: Stdout::Redirected,
    }
}

struct NoSchemas;

impl crate::Schemas for NoSchemas {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        std::ops::RangeInclusive::new(1, 0)
    }

    fn render(&self, _: u32) -> Option<String> {
        None
    }
}

/// `ltk evaluate <args>` over a project with no config (so every command is
/// allowed, with the note that nothing is gated), the payload `payload`.
fn run(args: &[&str], payload: &str, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let context = context();
    let catalog = crate::catalog(&[command_rules::EN_US]).expect("the catalog");
    let words = ["ltk", "evaluate"]
        .into_iter()
        .chain(args.iter().copied())
        .map(Into::into);
    let invocation = match crate::parse(words, &context, &catalog, out, err) {
        Ok(invocation) => invocation,
        Err(code) => return code,
    };
    let wire = Wire;
    let engines: [&dyn HookEngine; 1] = [&wire];
    let input = Canned(payload.as_bytes().to_vec());
    let config = crate::config::NoConfig;
    crate::testing::with_config(&config, &NoSchemas, |reading| {
        let wiring = Wiring {
            engines: &engines,
            input: &input,
            ..*reading
        };
        crate::run(invocation, &context, &wiring, &catalog, out, err)
    })
}

#[test]
fn test_evaluate_reads_gos_flags_and_defaults() {
    let context = context();
    let catalog = crate::catalog(&[command_rules::EN_US]).expect("the catalog");
    let parsed = |args: &[&str]| {
        let words = ["ltk", "evaluate"]
            .into_iter()
            .chain(args.iter().copied())
            .map(Into::into);
        crate::parse(words, &context, &catalog, &mut Vec::new(), &mut Vec::new())
            .map(|invocation| invocation.command)
    };
    assert_eq!(
        parsed(&[]),
        Ok(crate::Command::Evaluate {
            config: None,
            shell: None,
            engine: "claude-code".to_string(),
            write_upgrades: false,
        })
    );
    assert_eq!(
        parsed(&[
            "--config",
            "c.yaml",
            "--shell=zsh",
            "--engine",
            "x",
            "--write-upgrades"
        ]),
        Ok(crate::Command::Evaluate {
            config: Some("c.yaml".to_string()),
            shell: Some("zsh".to_string()),
            engine: "x".to_string(),
            write_upgrades: true,
        })
    );
    // No operands: Go's `cobra.NoArgs`, refused as every usage error is.
    assert_eq!(parsed(&["extra"]), Err(48));
}

// Go's help for evaluate: its long text and its three flags, word for word.
#[test]
fn test_evaluate_help_is_gos() {
    let mut out = Vec::new();
    let code = run(&["--help"], "", &mut out, &mut Vec::new());
    assert_eq!(code, 0);
    let help = String::from_utf8(out).expect("UTF-8");
    let go = include_str!("../fixtures/go/evaluate-help.txt");
    for block in go.split("\n\n") {
        // The global flags Go lists are this binary's own (`--write-upgrades`
        // is a flag of each command that reads a config here).
        if block.starts_with("Global Flags:") {
            continue;
        }
        if block.starts_with("Flags:") {
            // The columns are laid out for the flags a command has: Rust's
            // lists its own `--write-upgrades` here, so only the words are
            // compared.
            let squeezed = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
            let ours = squeezed(&help);
            for line in block.lines().skip(1) {
                assert!(
                    ours.contains(&squeezed(line)),
                    "a flag line of Go's: {line:?}\n{help}"
                );
            }
            continue;
        }
        assert!(
            help.contains(block),
            "a block of Go's help: {block:?}\n{help}"
        );
    }
}

// An allow is silent; its stderr note is said and the exit is 0.
#[test]
fn test_an_allow_writes_no_decision_and_exits_zero() {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&[], "", &mut out, &mut err);
    assert_eq!(code, 0);
    assert!(out.is_empty());
    assert!(
        String::from_utf8_lossy(&err).contains("nothing is being gated"),
        "{:?}",
        String::from_utf8_lossy(&err)
    );
}

// stdout carries the decision: if it cannot be delivered the host never sees
// the deny, so the failure is said, and the exit is 32 (the family's failed).
#[test]
fn test_a_decision_that_cannot_be_written_is_the_one_error() {
    let mut err = Vec::new();
    let code = run(&["--engine", "no-such"], "ls", &mut Broken, &mut err);
    assert_eq!(code, 32);
    // Said as every failure is: the json envelope off a terminal.
    let envelope: serde_json::Value = serde_json::from_slice(&err).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-decision-not-written");
    assert_eq!(envelope["message"], "write decision: broken pipe");
}

// stderr carries a diagnostic and nothing else, and the only channel a failed
// diagnostic write could be reported on is stderr: a broken one never turns
// a decision into a non-zero exit, which a host reads as an allow.
#[test]
fn test_a_lost_diagnostic_never_changes_the_exit() {
    let mut out = Vec::new();
    assert_eq!(run(&[], "ls", &mut out, &mut Broken), 0);
    let mut out = Vec::new();
    let code = run(&["--engine", "no-such"], "ls", &mut out, &mut Broken);
    assert_eq!(code, 0, "an unknown engine is a deny, exit 0");
    assert!(String::from_utf8_lossy(&out).starts_with("DENY:ltk is misconfigured"));
}
