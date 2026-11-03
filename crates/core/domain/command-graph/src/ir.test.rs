//! The IR and its walk, Go's `ir` tests ported one for one
//! (`ir_test.go`, `walkdepth_test.go`). Two of Go's have nothing to port
//! to: the cycle checks (`TestNestedIsAcyclicByConstruction` and its
//! detector), since a script owns its nested scripts by value and no
//! graph built of them can reach itself; and the nil walk
//! (`TestWalkNil`), since there is no nil script.

use std::ops::ControlFlow;

use super::{Connector, Job, Pipeline, Redirect, Script, SimpleCommand};
use crate::Shell;

fn command(argv: &[&str]) -> SimpleCommand {
    SimpleCommand {
        argv: argv.iter().map(|w| w.to_string()).collect(),
        ..SimpleCommand::default()
    }
}

fn script(shell: Shell, pipelines: Vec<Pipeline>) -> Script {
    Script { shell, pipelines }
}

fn pipeline(connector: Connector, commands: Vec<SimpleCommand>) -> Pipeline {
    Pipeline {
        connector,
        commands,
    }
}

/// `a && b | c $(d)`, with `d` embedded in `c`.
fn nested() -> Script {
    let mut c = command(&["c"]);
    c.nested = vec![script(
        Shell::Bash,
        vec![pipeline(Connector::First, vec![command(&["d"])])],
    )];
    script(
        Shell::Bash,
        vec![
            pipeline(Connector::First, vec![command(&["a"])]),
            pipeline(Connector::And, vec![command(&["b"]), c]),
        ],
    )
}

fn programs(script: &Script) -> Vec<&str> {
    script.commands().iter().map(|c| c.program()).collect()
}

#[test]
fn test_commands_are_in_pre_order_nested_included() {
    assert_eq!(programs(&nested()), ["a", "b", "c", "d"]);
}

#[test]
fn test_a_nested_script_is_walked_where_its_command_stands() {
    // `a $(b $(c)) $(d); e`: each nested script whole, in order, before
    // the next command of its owner.
    let mut inner = command(&["b"]);
    inner.nested = vec![script(
        Shell::Bash,
        vec![pipeline(Connector::First, vec![command(&["c"])])],
    )];
    let mut a = command(&["a"]);
    a.nested = vec![
        script(Shell::Bash, vec![pipeline(Connector::First, vec![inner])]),
        script(
            Shell::Bash,
            vec![pipeline(Connector::First, vec![command(&["d"])])],
        ),
    ];
    let outer = script(
        Shell::Bash,
        vec![
            pipeline(Connector::First, vec![a]),
            pipeline(Connector::Sequence, vec![command(&["e"])]),
        ],
    );
    assert_eq!(programs(&outer), ["a", "b", "c", "d", "e"]);
}

#[test]
fn test_the_walk_stops_when_the_visitor_breaks() {
    let mut visited = Vec::new();
    let walked = nested().walk(|_, c| {
        visited.push(c.program().to_string());
        match c.program() {
            "b" => ControlFlow::Break("b"),
            _ => ControlFlow::Continue(()),
        }
    });
    assert_eq!(walked, ControlFlow::Break("b"));
    assert_eq!(visited, ["a", "b"]);
}

#[test]
fn test_a_whole_walk_continues() {
    let walked: ControlFlow<()> = nested().walk(|_, _| ControlFlow::Continue(()));
    assert_eq!(walked, ControlFlow::Continue(()));
}

#[test]
fn test_program_and_args() {
    let c = command(&["go", "test", "./..."]);
    assert_eq!(c.program(), "go");
    assert_eq!(c.args(), ["test", "./..."]);
    let only = command(&["go"]);
    assert_eq!(only.args(), [] as [&str; 0]);
    let empty = SimpleCommand::default();
    assert_eq!(empty.program(), "");
    assert_eq!(empty.args(), [] as [&str; 0]);
}

#[test]
fn test_a_bare_redirect_is_a_command_with_no_program() {
    let bare = SimpleCommand {
        redirects: vec![Redirect {
            op: ">".to_string(),
            target: "/etc/passwd".to_string(),
        }],
        ..SimpleCommand::default()
    };
    let s = script(Shell::Bash, vec![pipeline(Connector::First, vec![bare])]);
    let commands = s.commands();
    assert_eq!(commands.len(), 1);
    assert_eq!(commands[0].program(), "");
    assert_eq!(commands[0].redirects.len(), 1);
}

#[test]
fn test_an_empty_script_has_no_commands() {
    assert!(script(Shell::Bash, Vec::new()).commands().is_empty());
    let empty_pipeline = script(Shell::Bash, vec![pipeline(Connector::First, Vec::new())]);
    assert!(empty_pipeline.commands().is_empty());
}

/// A chain of `depth` nested scripts, each owning one command, as a
/// frontend makes of `$( $( ... ) )`.
fn deep(depth: usize) -> Script {
    let mut current = script(
        Shell::Bash,
        vec![pipeline(Connector::First, vec![command(&["echo", "hi"])])],
    );
    for _ in 0..depth {
        let mut echo = command(&["echo"]);
        echo.nested = vec![current];
        current = script(Shell::Bash, vec![pipeline(Connector::First, vec![echo])]);
    }
    current
}

/// Go's TestWalkHandlesDeepAcyclicNesting: no depth a parser hands back
/// exhausts the walk, nor dropping what was walked.
#[test]
fn test_the_walk_takes_any_depth_of_nesting() {
    const DEPTH: usize = 20_000;
    let deep = deep(DEPTH);
    let mut seen = 0;
    let walked: ControlFlow<()> = deep.walk(|_, _| {
        seen += 1;
        ControlFlow::Continue(())
    });
    assert_eq!(walked, ControlFlow::Continue(()));
    assert_eq!(seen, DEPTH + 1);
    drop(deep);
}

/// Go's TestFrontendProducedGraphsAreAcyclic, the part a value-owned
/// graph keeps: a wrapper's body is reachable from the wrapper.
#[test]
fn test_a_wrapper_body_is_reached_from_the_wrapper() {
    let mut bash = command(&["bash", "-c", "git push"]);
    bash.nested = vec![script(
        Shell::Bash,
        vec![pipeline(Connector::First, vec![command(&["git", "push"])])],
    )];
    let outer = script(Shell::Bash, vec![pipeline(Connector::First, vec![bash])]);
    let commands = outer.commands();
    assert_eq!(commands.len(), 2);
    assert_eq!(commands[1].argv.join(" "), "git push");
}

/// Go's TestShellIsPartOfTheGraphContract: the visitor is handed the
/// script that owns each command, in that script's own dialect.
#[test]
fn test_each_command_is_visited_with_its_owning_script() {
    let mut cmd_exe = command(&["cmd.exe", "/c", "del /f x"]);
    cmd_exe.nested = vec![script(
        Shell::Cmd,
        vec![pipeline(
            Connector::First,
            vec![command(&["del", "/f", "x"])],
        )],
    )];
    let outer = script(Shell::Bash, vec![pipeline(Connector::First, vec![cmd_exe])]);
    let mut owners = Vec::new();
    let _: ControlFlow<()> = outer.walk(|owner, c| {
        owners.push((owner.shell, c.program().to_string()));
        ControlFlow::Continue(())
    });
    assert_eq!(
        owners,
        [
            (Shell::Bash, "cmd.exe".to_string()),
            (Shell::Cmd, "del".to_string())
        ]
    );
}

#[test]
fn test_a_command_runs_in_the_foreground_unless_marked() {
    assert_eq!(SimpleCommand::default().job, Job::Foreground);
    assert_eq!(Connector::default(), Connector::First);
}
