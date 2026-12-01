//! The reading, case by case where the recorded surface does not pin it
//! alone: which flags a command sees, what an error keeps, and pflag's
//! words for each malformed word.

use super::{read, Flag, FlagKind, Kind, Reading, Spec, Usage, Values};

/// A tree: a root with a persistent `--format` and a `--loud` switch
/// (`-l`), `show` (which shadows `--format` with its own, default `x`)
/// and `list`, and cobra's `help`.
fn tree() -> Spec<&'static str> {
    let text = |name, default| Flag {
        name,
        usage: String::new(),
        kind: FlagKind::Text { default },
    };
    let command = |usage: &str, kind, local| Spec {
        usage: usage.to_string(),
        short: String::new(),
        long: String::new(),
        example: String::new(),
        kind,
        local,
        persistent: Vec::new(),
        commands: Vec::new(),
    };
    Spec {
        persistent: vec![
            text("format", ""),
            Flag {
                name: "loud",
                usage: String::new(),
                kind: FlagKind::Switch {
                    shorthand: Some(b'l'),
                },
            },
        ],
        commands: vec![
            command("show", Kind::Runs("show"), vec![text("format", "x")]),
            command("list", Kind::Runs("list"), Vec::new()),
            command("help [command]", Kind::Help, Vec::new()),
        ],
        ..command("tool", Kind::Group, Vec::new())
    }
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// The action and flags `args` run with.
fn ran(args: &[&str]) -> (&'static str, Values) {
    let tree = Box::leak(Box::new(tree()));
    match read(tree, &words(args)) {
        Reading::Run { action, values, .. } => (*action, values),
        other => panic!("{args:?} does not run: {other:?}"),
    }
}

/// Why `args` do not read, and the root's `--format` set before it.
fn failed(args: &[&str]) -> (Usage, Option<String>) {
    match read(&tree(), &words(args)) {
        Reading::Failed { error, values } => (error, values.on_root("format").map(str::to_string)),
        other => panic!("{args:?} reads: {other:?}"),
    }
}

/// The names along the path of the help `args` ask for.
fn helped(args: &[&str]) -> Vec<String> {
    match read(&tree(), &words(args)) {
        Reading::Help(path) => path.iter().map(|spec| spec.usage.clone()).collect(),
        other => panic!("{args:?} is no help: {other:?}"),
    }
}

#[test]
fn test_a_command_runs_with_its_flags_and_its_words() {
    // Words after `--` are no flags, whatever they look like.
    let (action, values) = ran(&["--format", "j", "list", "a", "--", "--bogus", "-z"]);
    assert_eq!(action, "list");
    assert_eq!(values.on_root("format"), Some("j"));
    assert_eq!(values.text("format"), Some("j"));
    let (_, values) = ran(&["list"]);
    assert_eq!(values.on_root("format"), None);
    assert_eq!(values.text("format"), Some(""));
    assert_eq!(values.text("bogus"), None);
}

#[test]
fn test_the_last_value_wins_in_either_spelling() {
    let (_, values) = ran(&["list", "--format=a", "--format", "b"]);
    assert_eq!(values.on_root("format"), Some("b"));
    let (_, values) = ran(&["list", "--format", "a", "--format="]);
    assert_eq!(values.on_root("format"), Some(""));
}

// A command's own flag shadows the root's: it takes the words, and the
// root's is never set.
#[test]
fn test_a_commands_own_flag_shadows_the_roots() {
    let (action, values) = ran(&["--format", "j", "show"]);
    assert_eq!(action, "show");
    assert_eq!(values.text("format"), Some("j"));
    assert_eq!(values.on_root("format"), None);
    let (_, values) = ran(&["show"]);
    assert_eq!(values.text("format"), Some("x"));
}

// A word that names a command after a flag's value, or a switch, is found;
// `--` ends the search.
#[test]
fn test_the_command_is_found_past_flags_and_their_values() {
    assert_eq!(ran(&["--loud", "list"]).0, "list");
    assert_eq!(ran(&["-l", "list"]).0, "list");
    assert_eq!(ran(&["--format", "show", "list"]).0, "list");
    assert_eq!(helped(&["--", "list"]), words(&["tool"]));
    // A flag the root does not know yet takes the next word as its value,
    // so the command is never found and the flag is refused at the root.
    assert_eq!(
        failed(&["--bogus", "list"]).0,
        Usage::UnknownFlag {
            name: "bogus".to_string()
        }
    );
}

#[test]
fn test_switches_take_bools_and_clusters() {
    let (_, values) = ran(&["list", "-ll", "--loud=false"]);
    assert_eq!(values.on_root("format"), None);
    assert_eq!(
        failed(&["list", "--loud=maybe"]).0,
        Usage::NotABool {
            value: "maybe".to_string(),
            flag: "-l, --loud".to_string()
        }
    );
    assert_eq!(
        failed(&["list", "-l=maybe"]).0,
        Usage::NotABool {
            value: "maybe".to_string(),
            flag: "-l, --loud".to_string()
        }
    );
    for value in [
        "1", "t", "T", "TRUE", "true", "True", "0", "f", "F", "FALSE", "false", "False",
    ] {
        ran(&["list", &format!("--loud={value}")]);
    }
}

// An error keeps the root's --format a word set before it, never one after.
#[test]
fn test_an_error_keeps_the_flags_set_before_it() {
    assert_eq!(
        failed(&["--format", "j", "list", "-z"]),
        (
            Usage::UnknownShorthand {
                shorthand: b'z',
                cluster: "z".to_string()
            },
            Some("j".to_string())
        )
    );
    assert_eq!(
        failed(&["list", "-lzq", "--format", "j"]),
        (
            Usage::UnknownShorthand {
                shorthand: b'z',
                cluster: "zq".to_string()
            },
            None
        )
    );
    assert_eq!(
        failed(&["list", "--format=j", "--format"]),
        (
            Usage::NeedsArgument {
                word: "--format".to_string()
            },
            Some("j".to_string())
        )
    );
    assert_eq!(
        failed(&["list", "--=x"]).0,
        Usage::BadSyntax {
            word: "--=x".to_string()
        }
    );
    // `-l=` is `-l`, then a shorthand `=`.
    assert_eq!(
        failed(&["list", "-l="]).0,
        Usage::UnknownShorthand {
            shorthand: b'=',
            cluster: "=".to_string()
        }
    );
    assert_eq!(
        failed(&["list", "---x"]).0,
        Usage::BadSyntax {
            word: "---x".to_string()
        }
    );
}

#[test]
fn test_an_unknown_command_suggests_the_close_ones() {
    let unknown = |args: &[&str]| match failed(args).0 {
        Usage::UnknownCommand {
            command,
            program,
            suggestions,
        } => (command, program, suggestions),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        unknown(&["lsit"]),
        ("lsit".to_string(), "tool".to_string(), words(&["list"]))
    );
    assert_eq!(unknown(&["SH"]).2, words(&["show"]));
    assert_eq!(unknown(&["s"]).2, words(&["show"]));
    assert_eq!(unknown(&["xyzzy"]).2, Vec::<String>::new());
    // The help command is never suggested.
    assert_eq!(unknown(&["hepl"]).2, Vec::<String>::new());
    assert_eq!(unknown(&["--format", "j", "lis"]).2, words(&["list"]));
}

#[test]
fn test_help_is_asked_for_by_flag_command_or_a_group() {
    assert_eq!(helped(&["list", "-h", "x"]), words(&["tool", "list"]));
    assert_eq!(helped(&["list", "--help"]), words(&["tool", "list"]));
    assert_eq!(helped(&["-lh"]), words(&["tool"]));
    assert_eq!(helped(&[]), words(&["tool"]));
    assert_eq!(helped(&["help", "show", "x"]), words(&["tool", "show"]));
    assert_eq!(helped(&["help"]), words(&["tool"]));
    assert_eq!(helped(&["help", "-h"]), words(&["tool", "help [command]"]));
    assert!(matches!(
        read(&tree(), &words(&["help", "bogus", "x"])),
        Reading::UnknownTopic(w) if w == words(&["bogus", "x"])
    ));
    assert!(matches!(read(&tree(), &words(&["-v"])), Reading::Version));
    assert!(matches!(read(&tree(), &words(&["-hv"])), Reading::Help(_)));
    // Only the root takes --version.
    assert_eq!(
        failed(&["list", "-v"]).0,
        Usage::UnknownShorthand {
            shorthand: b'v',
            cluster: "v".to_string()
        }
    );
}

/// `tool strict`, which takes no words but its flags, under `tool group`,
/// a group that takes any.
fn strict_tree() -> Spec<&'static str> {
    let command = |usage: &str, kind, commands| Spec {
        usage: usage.to_string(),
        short: String::new(),
        long: String::new(),
        example: String::new(),
        kind,
        local: Vec::new(),
        persistent: Vec::new(),
        commands,
    };
    command(
        "tool",
        Kind::Group,
        vec![command(
            "group",
            Kind::Group,
            vec![command(
                "strict",
                Kind::RunsWithoutArgs("strict"),
                Vec::new(),
            )],
        )],
    )
}

// A command that takes no words refuses one as an unknown command, named by
// the command's whole path, after help; a group answers its help for any.
#[test]
fn test_a_command_that_takes_no_words_refuses_one_as_an_unknown_command() {
    let tree = strict_tree();
    match read(&tree, &words(&["group", "strict"])) {
        Reading::Run { action, .. } => assert_eq!(*action, "strict"),
        other => panic!("{other:?}"),
    }
    match read(&tree, &words(&["group", "strict", "extra"])) {
        Reading::Failed { error, .. } => assert_eq!(
            error,
            Usage::UnknownCommand {
                command: "extra".to_string(),
                program: "tool group strict".to_string(),
                suggestions: Vec::new(),
            }
        ),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        read(&tree, &words(&["group", "strict", "extra", "--help"])),
        Reading::Help(_)
    ));
    // A word a group has no command for is an unknown command, not its help.
    assert!(matches!(
        read(&tree, &words(&["group", "bogus"])),
        Reading::Failed {
            error: Usage::UnknownCommand { .. },
            ..
        }
    ));
}
