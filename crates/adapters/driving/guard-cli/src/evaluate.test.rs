//! `evaluate`'s command line: the flags it reads, the engine it picks from
//! the adapters it is given, and that an engine it has none for is the one
//! refusal.

use std::io;

use coded_diagnostic::Diagnostic;
use guard_ports::{HookAdapter, HookInput, HookOutput, HookRequest, HookResponse, HookTarget};

use crate::{catalog, parse, run, Command, Context, Stdout, Wiring};

fn context() -> Context {
    Context {
        program: "ltk",
        version: "0.0.0",
        lock_protocol: 2,
        stdout: Stdout::Redirected,
    }
}

fn read(args: &[&str]) -> Result<Command, u8> {
    let catalog = catalog(&[]).expect("the catalog");
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    parse(
        words,
        &context(),
        &catalog,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .map(|invocation| invocation.command)
}

#[test]
fn test_the_flags_are_read_into_the_command() {
    assert_eq!(
        read(&["evaluate"]),
        Ok(Command::Evaluate {
            config: None,
            shell: None,
            engine: "claude-code".to_string()
        })
    );
    assert_eq!(
        read(&[
            "evaluate",
            "--engine",
            "opencode",
            "--config=c.yaml",
            "--shell",
            "bash"
        ]),
        Ok(Command::Evaluate {
            config: Some("c.yaml".to_string()),
            shell: Some("bash".to_string()),
            engine: "opencode".to_string()
        })
    );
}

/// A host that answers every payload with an allow that names itself.
struct Named(&'static str);

impl HookAdapter for Named {
    fn name(&self) -> &'static str {
        self.0
    }

    fn decode(&self, _input: &[u8]) -> Result<HookRequest, Box<dyn Diagnostic>> {
        Ok(HookRequest {
            tool: "t".to_string(),
            target: HookTarget::Command("ls".to_string()),
            shell: None,
        })
    }

    fn encode(&self, _response: &HookResponse) -> HookOutput {
        HookOutput {
            stdout: self.0.as_bytes().to_vec(),
            stderr: format!("{} said so", self.0).into_bytes(),
            exit: 3,
        }
    }
}

/// No schemas: `evaluate` prints none.
struct NoSchemas;

impl crate::Schemas for NoSchemas {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        std::ops::RangeInclusive::new(1, 0)
    }

    fn render(&self, _: u32) -> Option<String> {
        None
    }
}

struct Input(&'static str);

impl HookInput for Input {
    fn read(&self) -> io::Result<Vec<u8>> {
        Ok(self.0.as_bytes().to_vec())
    }
}

/// `args` run over these hosts, the exit and the streams.
fn ask(args: &[&str]) -> (u8, String, String) {
    let catalog = catalog(&[]).expect("the catalog");
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    let invocation = parse(
        words,
        &context(),
        &catalog,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .expect("a command");
    let (one, two) = (Named("one"), Named("two"));
    let hosts: [&dyn HookAdapter; 2] = [&one, &two];
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::testing::with_wiring(&NoSchemas, |inert| {
        let wiring = Wiring {
            hooks: &hosts,
            input: &Input("payload"),
            ..Wiring::reading(&crate::config::NoConfig, &NoSchemas, inert.manage)
        };
        run(
            invocation,
            &context(),
            &wiring,
            &catalog,
            &mut out,
            &mut err,
        )
    });
    (
        code,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

// The engine named picks the host that answers, whatever the order of the
// hosts, and its exit code is the process's.
#[test]
fn test_the_named_engine_answers_in_its_own_protocol() {
    for engine in ["one", "two"] {
        let (code, stdout, stderr) = ask(&["evaluate", "--engine", engine]);
        assert_eq!(code, 3, "{engine}");
        assert_eq!(stdout, engine);
        assert!(stderr.contains(&format!("{engine} said so")), "{stderr}");
    }
}

// A name no host answers to is refused, saying which there are; nothing is
// decided and nothing is written to stdout.
#[test]
fn test_an_engine_no_host_answers_to_is_refused() {
    let (code, stdout, stderr) = ask(&["evaluate", "--engine", "emacs"]);
    assert_eq!(code, 48);
    assert_eq!(stdout, "");
    let envelope: serde_json::Value = serde_json::from_str(&stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-unknown-hook-engine");
    assert_eq!(
        envelope["message"],
        "unknown --engine \"emacs\"; this ltk answers the hook of: one, two"
    );
}
