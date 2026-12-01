//! `config schema` as the command line answers it, over schemas of a fake
//! reader.

use std::ops::RangeInclusive;

use crate::{catalog, parse, run, Command, Context, Stdout};

use super::Schemas;

/// Three generations, each "schema" naming itself.
struct Fake;

impl Schemas for Fake {
    fn generations(&self) -> RangeInclusive<u32> {
        0..=2
    }

    fn render(&self, generation: u32) -> Option<String> {
        self.generations()
            .contains(&generation)
            .then(|| format!("{{\"generation\": {generation}}}\n"))
    }
}

fn context() -> Context {
    Context {
        program: "ltk",
        version: "0.0.0",
        lock_protocol: 2,
        stdout: Stdout::Redirected,
    }
}

/// `args` answered: the exit code, stdout and stderr.
fn ask(args: &[&str]) -> (u8, String, String) {
    let context = context();
    let catalog = catalog(&[]).expect("the catalog");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    let code = match parse(words, &context, &catalog, &mut out, &mut err) {
        Ok(invocation) => crate::testing::with_wiring(&Fake, |wiring| {
            run(invocation, &context, wiring, &catalog, &mut out, &mut err)
        }),
        Err(code) => code,
    };
    (
        code,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

#[test]
fn test_config_schema_prints_the_current_generations_schema() {
    assert_eq!(
        ask(&["config", "schema"]),
        (0, "{\"generation\": 2}\n".to_string(), String::new())
    );
}

#[test]
fn test_schema_version_picks_a_generation() {
    for (args, generation) in [
        (&["config", "schema", "--schema-version", "0"][..], 0),
        (&["config", "schema", "--schema-version=1"], 1),
        (&["config", "schema", "--schema-version", "2"], 2),
    ] {
        assert_eq!(
            ask(args),
            (
                0,
                format!("{{\"generation\": {generation}}}\n"),
                String::new()
            ),
            "{args:?}"
        );
    }
}

#[test]
fn test_the_flag_is_read_into_the_command() {
    let context = context();
    let catalog = catalog(&[]).expect("the catalog");
    let read = |args: &[&str]| {
        let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
        parse(words, &context, &catalog, &mut Vec::new(), &mut Vec::new())
            .map(|invocation| invocation.command)
    };
    assert_eq!(
        read(&["config", "schema"]),
        Ok(Command::ConfigSchema {
            schema_version: None
        })
    );
    assert_eq!(
        read(&["config", "schema", "--schema-version", "1"]),
        Ok(Command::ConfigSchema {
            schema_version: Some("1".to_string())
        })
    );
}

// A generation with no schema is refused, naming the ones there are.
#[test]
fn test_a_generation_with_no_schema_is_refused() {
    assert_eq!(
        ask(&["config", "schema", "--schema-version", "3"]),
        (
            1,
            String::new(),
            "ltk: no schema for config generation 3 (the generations are 0 to 2)\n".to_string()
        )
    );
}

#[test]
fn test_a_generation_that_is_no_integer_is_refused() {
    for text in ["x", "-1", "1.5", "2x"] {
        assert_eq!(
            ask(&["config", "schema", "--schema-version", text]),
            (
                1,
                String::new(),
                format!("ltk: --schema-version must be a non-negative integer, not \"{text}\"\n")
            ),
            "{text}"
        );
    }
}

// `config` is a group: help names its command, and the root's help names it.
#[test]
fn test_config_is_a_group_with_a_schema_command() {
    let (code, stdout, _) = ask(&["config", "--help"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("schema") && stdout.contains("Print the JSON Schema"),
        "{stdout}"
    );
    let (code, stdout, _) = ask(&["config"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Available Commands:"), "{stdout}");
    let (_, root, _) = ask(&["--help"]);
    assert!(root.contains("\n  config "), "{root}");
    let (_, schema_help, _) = ask(&["config", "schema", "--help"]);
    assert!(schema_help.contains("--schema-version"), "{schema_help}");
}
