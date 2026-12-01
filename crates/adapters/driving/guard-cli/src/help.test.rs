//! The help's layout, proven on Go ltk's own command tree: this binary's
//! commands plus the ones it does not have (fixtures/divergences.yaml),
//! read and laid out here, give Go's recorded help byte for byte. The
//! binary's own help is the same layout over its own tree.

use super::{help, unknown_topic};
use crate::cobra::{read, Flag, FlagKind, Kind, Reading, Spec};
use crate::parity::{go_surface, go_version};

/// `spec` with each action `Some`, so Go's commands this binary has not
/// can sit beside its own as `None`.
fn ours<A: Clone>(spec: &Spec<A>) -> Spec<Option<A>> {
    Spec {
        usage: spec.usage.clone(),
        short: spec.short.clone(),
        long: spec.long.clone(),
        example: spec.example.clone(),
        kind: match &spec.kind {
            Kind::Group => Kind::Group,
            Kind::Help => Kind::Help,
            Kind::Runs(action) => Kind::Runs(Some(action.clone())),
            Kind::RunsWithoutArgs(action) => Kind::RunsWithoutArgs(Some(action.clone())),
        },
        local: spec.local.clone(),
        persistent: spec.persistent.clone(),
        commands: spec.commands.iter().map(ours).collect(),
    }
}

/// A command of Go's this binary does not have, by its short line.
fn theirs(name: &str, short: &str) -> Spec<Option<crate::Action>> {
    Spec {
        usage: name.to_string(),
        short: short.to_string(),
        long: String::new(),
        example: String::new(),
        kind: Kind::Runs(None),
        local: Vec::new(),
        persistent: Vec::new(),
        commands: Vec::new(),
    }
}

/// Go ltk 0.7's command tree: this binary's without `config` (not Go's),
/// plus `check`, `evaluate` and `manage` (their slices to come),
/// `completion` and the root's `--write-upgrades` (dropped by L9), in the
/// order Go adds them.
fn go_tree() -> Spec<Option<crate::Action>> {
    let mut root = ours(&crate::commands("ltk"));
    root.commands.retain(|command| command.usage != "config");
    root.commands.splice(
        0..0,
        [
            theirs(
                "evaluate",
                "Evaluate a hook payload from stdin and emit an allow/deny decision",
            ),
            theirs(
                "check",
                "Check whether a shell command would be allowed (structured output)",
            ),
            theirs(
                "manage",
                "Install or remove the pre-tool hook in your LLM agent's config",
            ),
        ],
    );
    root.commands.push(theirs(
        "completion",
        "Generate the autocompletion script for the specified shell",
    ));
    root.persistent.push(Flag {
        name: "write-upgrades",
        usage: "Persist in-memory upgrades of older-format files (a config's old file is kept as \
                <file>.bak; version-controlled project content keeps none, git holds it)"
            .to_string(),
        kind: FlagKind::Switch { shorthand: None },
    });
    root
}

// Every recorded case Go answers with help, an unknown help topic or the
// version line reads so on Go's tree, and is laid out as Go laid it out.
#[test]
fn test_help_is_laid_out_as_cobra_lays_out_gos_commands() {
    let tree = go_tree();
    let mut helped = 0;
    for case in go_surface() {
        let (stdout, stderr) = match read(&tree, &case.args) {
            Reading::Help(path) => (help(&path), String::new()),
            Reading::UnknownTopic(words) => (String::new(), unknown_topic(&tree, &words)),
            Reading::Version => (format!("ltk version {}\n", go_version()), String::new()),
            _ => continue,
        };
        helped += 1;
        assert_eq!(case.code, 0, "{:?}", case.args);
        assert_eq!(stdout, case.stdout, "{:?}: stdout", case.args);
        assert_eq!(stderr, case.stderr, "{:?}: stderr", case.args);
    }
    assert!(helped > 30, "the recorded help is there: {helped}");
}

// Go answers no recorded case with help that Go's tree does not read as
// help: none is skipped by the test above.
#[test]
fn test_every_recorded_help_reads_as_help() {
    let tree = go_tree();
    for case in go_surface() {
        let helped =
            case.stdout.contains("Usage:") || case.stderr.starts_with("Unknown help topic");
        let read_as_help = matches!(
            read(&tree, &case.args),
            Reading::Help(_) | Reading::UnknownTopic(_)
        );
        assert_eq!(read_as_help, helped, "{:?}", case.args);
    }
}

/// A command `usage` with these flags of its own, under a root.
fn under_root(flags: Vec<Flag>) -> Spec<()> {
    Spec {
        usage: "tool".to_string(),
        short: "A tool".to_string(),
        long: String::new(),
        example: String::new(),
        kind: Kind::Group,
        local: Vec::new(),
        persistent: Vec::new(),
        commands: vec![Spec {
            usage: "run".to_string(),
            short: "Run it".to_string(),
            long: "Runs it.  \n\n".to_string(),
            example: "  tool run".to_string(),
            kind: Kind::Runs(()),
            local: flags,
            persistent: Vec::new(),
            commands: Vec::new(),
        }],
    }
}

// A command's help: its long text right-trimmed, the usage line with
// [flags], the examples, its flags aligned on the longest, a text flag's
// non-empty default quoted, no Global Flags section when nothing is
// inherited.
#[test]
fn test_a_commands_help_aligns_its_flags_and_quotes_a_default() {
    let root = under_root(vec![
        Flag {
            name: "zeta",
            usage: "the last".to_string(),
            kind: FlagKind::Text { default: "a\"b" },
        },
        Flag {
            name: "alpha",
            usage: "the first".to_string(),
            kind: FlagKind::Switch {
                shorthand: Some(b'a'),
            },
        },
    ]);
    let path = [&root, &root.commands[0]];
    assert_eq!(
        help(&path),
        "Runs it.\n\nUsage:\n  tool run [flags]\n\nExamples:\n  tool run\n\nFlags:\n  \
         -a, --alpha         the first\n  -h, --help          help for run\n      \
         --zeta string   the last (default \"a\\\"b\")\n"
    );
}

// The root's command list pads each name to 11 at least, lists the help
// command, and the root's own help lists -h and -v.
#[test]
fn test_the_roots_help_lists_its_commands_padded() {
    let mut root = under_root(Vec::new());
    root.commands.push(Spec {
        usage: "help [command]".to_string(),
        kind: Kind::Help,
        ..root.commands[0].clone()
    });
    root.commands[1].short = "Help about any command".to_string();
    assert_eq!(
        help(&[&root]),
        "A tool\n\nUsage:\n  tool [command]\n\nAvailable Commands:\n  help        Help about \
         any command\n  run         Run it\n\nFlags:\n  -h, --help      help for tool\n  -v, \
         --version   version for tool\n\nUse \"tool [command] --help\" for more information \
         about a command.\n"
    );
}

// A usage that already says [flags] is not given it twice.
#[test]
fn test_a_usage_saying_flags_is_left_as_it_is() {
    let mut root = under_root(Vec::new());
    root.commands[0].usage = "run [flags] [file]".to_string();
    let path = [&root, &root.commands[0]];
    assert!(
        help(&path).contains("\n  tool run [flags] [file]\n"),
        "{}",
        help(&path)
    );
}
