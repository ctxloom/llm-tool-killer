//! `capabilities`: built from its table, and the table held to the command
//! tree both ways.

use std::ops::RangeInclusive;

use command_graph::Shell;
use serde_json::{json, Value};

use crate::cobra::{read, Kind, Reading, Spec};
use crate::{catalog, commands, parse, run, Context, Schemas, Stdout};

use super::{FORMATS, TABLE};

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

// Every command the table lists is a command of the tree: asking its help
// reaches it, not the group above it.
#[test]
fn test_every_listed_command_exists_in_the_tree() {
    let tree = commands("ltk");
    for row in TABLE {
        let mut asked = words(row.command);
        asked.push("--help".to_string());
        let Reading::Help(path) = read(&tree, &asked) else {
            panic!("{:?}: no help", row.command);
        };
        let named: Vec<&str> = path.iter().skip(1).map(|spec| spec.name()).collect();
        assert_eq!(
            named, row.command,
            "{:?} is not a command of the tree",
            row.command
        );
    }
}

/// Every command of `spec` that runs, by its words.
fn runnable(spec: &Spec<crate::Action>, at: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    for child in &spec.commands {
        if matches!(child.kind, Kind::Help) {
            continue;
        }
        at.push(child.name().to_string());
        if !matches!(child.kind, Kind::Group) {
            found.push(at.clone());
        }
        runnable(child, at, found);
        at.pop();
    }
}

// And the other way: a command added to the tree and not to the table is a
// command `capabilities` does not say it has.
#[test]
fn test_every_command_of_the_tree_is_listed() {
    let tree = commands("ltk");
    let mut found = Vec::new();
    runnable(&tree, &mut Vec::new(), &mut found);
    let listed: Vec<Vec<String>> = TABLE.iter().map(|row| words(row.command)).collect();
    for command in &found {
        assert!(
            listed.contains(command),
            "{command:?} is in the tree and not in the table"
        );
    }
    assert_eq!(found.len(), listed.len());
}

#[test]
fn test_no_command_and_no_feature_is_listed_twice() {
    let mut commands: Vec<_> = TABLE.iter().map(|row| row.command).collect();
    commands.sort();
    commands.dedup();
    assert_eq!(commands.len(), TABLE.len());
    let mut features: Vec<_> = TABLE.iter().filter_map(|row| row.feature).collect();
    features.sort();
    features.dedup();
    assert_eq!(
        features.len(),
        TABLE.iter().filter(|row| row.feature.is_some()).count()
    );
}

struct Generations;

impl Schemas for Generations {
    fn generations(&self) -> RangeInclusive<u32> {
        0..=2
    }

    fn render(&self, _: u32) -> Option<String> {
        None
    }
}

fn ask(args: &[&str], stdout: Stdout) -> (u8, String, String) {
    let context = Context {
        program: "ltk",
        version: "9.8.7",
        lock_protocol: 2,
        stdout,
    };
    let catalog = catalog(&[]).expect("the catalog");
    let invocation = parse(
        std::iter::once("ltk".into()).chain(args.iter().map(Into::into)),
        &context,
        &catalog,
        &mut Vec::new(),
        &mut Vec::new(),
    )
    .expect("a command");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = crate::testing::with_wiring(&Generations, |wiring| {
        run(invocation, &context, wiring, &catalog, &mut out, &mut err)
    });
    (
        code,
        String::from_utf8(out).expect("UTF-8"),
        String::from_utf8(err).expect("UTF-8"),
    )
}

#[test]
fn test_the_answer_is_built_from_the_table_and_the_wiring() {
    let (code, stdout, stderr) = ask(&["capabilities", "--format", "json"], Stdout::Redirected);
    assert_eq!((code, stderr.as_str()), (0, ""));
    let answer: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(answer["format"], 1);
    assert_eq!(answer["ltk_version"], "9.8.7");
    assert_eq!(answer["config_schema_versions"], json!([0, 1, 2]));
    let listed: Vec<String> = TABLE.iter().map(|row| row.command.join(" ")).collect();
    assert_eq!(answer["commands"], json!(listed));
    assert_eq!(answer["formats"], json!(FORMATS));
    // The engines are the wiring's: this one has none.
    assert_eq!(answer["engines"], json!([]));
    let shells: Vec<&str> = Shell::ALL.iter().map(|shell| shell.name()).collect();
    assert_eq!(answer["shells"], json!(shells));
    assert_eq!(answer["features"]["manage_status"], true);
    assert_eq!(answer["features"]["config_schema"], true);
    assert_eq!(answer["features"]["capabilities"], true);
    // A feature a command makes is there because the command is.
    for row in TABLE {
        if let Some(feature) = row.feature {
            assert_eq!(answer["features"][feature], true, "{feature}");
        }
    }
}

// Off a terminal it answers in JSON, on one in lines of text.
#[test]
fn test_it_answers_in_json_off_a_terminal_and_in_text_on_one() {
    let (_, piped, _) = ask(&["capabilities"], Stdout::Redirected);
    assert!(serde_json::from_str::<Value>(&piped).is_ok(), "{piped}");
    let (code, text, _) = ask(&["capabilities"], Stdout::Terminal);
    assert_eq!(code, 0);
    assert!(text.starts_with("ltk 9.8.7\n"), "{text}");
    assert!(text.contains("commands: "), "{text}");
    assert!(text.contains("manage status"), "{text}");
    assert!(serde_json::from_str::<Value>(&text).is_err());
}

// `manage status` with no engine wired answers an empty list, in the same
// format.
#[test]
fn test_manage_status_answers_in_the_family_format() {
    let (code, stdout, stderr) = ask(&["manage", "status"], Stdout::Redirected);
    assert_eq!((code, stderr.as_str()), (0, ""));
    let answer: Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(answer, json!({"format": 1, "engines": []}));
}

// Neither takes a word that is no flag's.
#[test]
fn test_neither_takes_arguments() {
    for args in [&["capabilities", "x"][..], &["manage", "status", "x"]] {
        let catalog = catalog(&[]).expect("the catalog");
        let context = Context {
            program: "ltk",
            version: "0",
            lock_protocol: 2,
            stdout: Stdout::Redirected,
        };
        let parsed = parse(
            std::iter::once("ltk".into()).chain(args.iter().map(Into::into)),
            &context,
            &catalog,
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert_eq!(parsed.err(), Some(48), "{args:?}");
    }
}

// A feature that is a flag is held to the tree too: its command line reads.
#[test]
fn test_every_flag_feature_is_a_command_line_that_reads() {
    let context = Context {
        program: "ltk",
        version: "0",
        lock_protocol: 2,
        stdout: Stdout::Redirected,
    };
    let catalog = crate::catalog(&[]).expect("the catalog");
    for (feature, args) in super::FLAG_FEATURES {
        let parsed = parse(
            std::iter::once("ltk".into()).chain(args.iter().map(Into::into)),
            &context,
            &catalog,
            &mut Vec::new(),
            &mut Vec::new(),
        );
        assert!(parsed.is_ok(), "{feature}: {args:?}");
    }
}
