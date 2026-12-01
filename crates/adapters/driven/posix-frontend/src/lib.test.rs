//! The POSIX frontend held to Go ltk 0.7 (ltk-rs-port.plan.md §S3): every
//! case of fixtures/lowering.jsonl lowered in each POSIX dialect as Go
//! lowers it (fixtures/go/lowering.jsonl, from Go's own shell frontend by
//! scripts/go-ltk-fixtures.sh), but for what the workspace's
//! fixtures/divergences.yaml lists under `lowering`; then the three
//! mitigations, the three closed gaps, the stall, the never-executes and
//! no-panics properties, the unresolvable words, and Go's own shell tests
//! ported one for one.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use coded_diagnostic::Arg;
use command_graph::{Redirect, Script, Shell};
use guard_ports::Frontend;
use serde_json::Value;

use crate::testing::{
    answer, argvs, bash, case_sources, go_lowerings, ir, lower, lower_in, lowering_divergences,
    programs, runs, Env, Rng,
};
use crate::{PosixFrontend, EXPANSION_LIMIT, NESTING_LIMIT, VALUE_LIMIT};

/// The longest any stall case may take (plan §S3: "each finish under a
/// stated bound", inferred there as 50 ms).
const STALL_BOUND: Duration = Duration::from_millis(50);

// ---- Lowering parity with Go ------------------------------------------

/// Every recorded case answers as Go does, in every dialect, but for the
/// cases a divergence lists, which must answer otherwise (else the entry
/// is stale).
#[test]
fn test_every_recorded_case_lowers_as_go_does_but_the_divergences() {
    let divergences = lowering_divergences();
    let mut differ = Vec::new();
    let mut stale = Vec::new();
    let mut same = 0;
    for go in go_lowerings() {
        let shell: Shell = go.shell.parse().expect("a recorded dialect");
        let rust = answer(&lower(shell, &go.src));
        let want = match &go.ir {
            Some(ir) if go.ok => serde_json::json!({"ok": true, "ir": ir}),
            _ => serde_json::json!({"ok": false}),
        };
        let listed: Vec<&str> = divergences
            .iter()
            .filter(|d| d.shell == go.shell && d.src == go.src)
            .map(|d| d.id.as_str())
            .collect();
        match (listed.is_empty(), rust == want) {
            (true, true) => same += 1,
            (true, false) => differ.push(format!(
                "{} {:?}\n    go:   {want}\n    rust: {rust}",
                go.shell, go.src
            )),
            (false, true) => stale.push(format!("{listed:?}: {} {:?}", go.shell, go.src)),
            (false, false) => {}
        }
    }
    assert!(
        differ.is_empty() && stale.is_empty(),
        "{same} cases answer as Go does;\n{} differ from Go unlisted:\n{}\n{} listed but answer as Go does:\n{}",
        differ.len(),
        differ.iter().take(40).cloned().collect::<Vec<_>>().join("\n"),
        stale.len(),
        stale.join("\n"),
    );
}

/// Every lowering case a divergence lists is a recorded case, so a typo
/// cannot list nothing.
#[test]
fn test_every_listed_lowering_case_is_recorded() {
    let recorded: Vec<(String, String)> = go_lowerings()
        .into_iter()
        .map(|g| (g.shell, g.src))
        .collect();
    for listed in lowering_divergences() {
        assert!(
            recorded.contains(&(listed.shell.clone(), listed.src.clone())),
            "{}: {} {:?} is no recorded case",
            listed.id,
            listed.shell,
            listed.src
        );
    }
}

/// Every case is recorded in every POSIX dialect, so the parity test
/// above covers the whole corpus (the spike's 809 and S3's own).
#[test]
fn test_every_case_is_recorded_in_every_posix_dialect() {
    let sources = case_sources();
    assert!(sources.len() >= 809, "the spike's corpus and S3's cases");
    let recorded = go_lowerings();
    assert_eq!(recorded.len(), sources.len() * 4);
    for (i, src) in sources.iter().enumerate() {
        let shells: Vec<&str> = recorded[i * 4..i * 4 + 4]
            .iter()
            .inspect(|g| assert_eq!(&g.src, src))
            .map(|g| g.shell.as_str())
            .collect();
        assert_eq!(shells, ["sh", "bash", "zsh", "mksh"]);
    }
}

#[test]
fn test_the_frontend_parses_the_posix_dialects() {
    let frontend = PosixFrontend::new(Env::fixture());
    assert_eq!(
        frontend.shells(),
        [Shell::Sh, Shell::Bash, Shell::Zsh, Shell::Mksh]
    );
}

/// A refusal salvages nothing, in the asked dialect (Go returns an empty
/// script beside the error).
#[test]
fn test_a_refusal_salvages_an_empty_script_in_its_dialect() {
    for shell in [Shell::Sh, Shell::Bash, Shell::Zsh, Shell::Mksh] {
        let failure = lower(shell, "echo $(").expect_err("an unclosed substitution");
        assert_eq!(failure.salvaged.shell, shell);
        assert!(failure.salvaged.pipelines.is_empty());
        assert_eq!(failure.reason.code(), "posix-frontend-syntax");
    }
}

/// Every script, nested ones included, is in the dialect asked for.
#[test]
fn test_nested_scripts_are_in_the_asked_dialect() {
    let script = lower(Shell::Zsh, "echo $(go test $(go vet))").expect("parses");
    assert_eq!(script.shell, Shell::Zsh);
    let mut shells = Vec::new();
    let mut stack = vec![&script];
    while let Some(s) = stack.pop() {
        shells.push(s.shell);
        for c in s.pipelines.iter().flat_map(|p| p.commands.iter()) {
            stack.extend(c.nested.iter());
        }
    }
    assert_eq!(shells, [Shell::Zsh, Shell::Zsh, Shell::Zsh]);
}

// ---- Mitigation 1: `( ( cmd ) )` (brush #1526) --------------------------

/// Taken tonight, for the owner's confirmation: brush reads `( (` as an
/// arithmetic command; the frontend re-reads one whose source opens with
/// two separate parentheses as the two subshells it is, as bash and Go do,
/// so the command inside is never hidden.
#[test]
fn test_nested_subshells_lower_to_the_command_inside() {
    for (src, want) in [
        (
            "( ( git push --force ) )",
            vec![vec!["git", "push", "--force"]],
        ),
        ("( ( shutdown ) )", vec![vec!["shutdown"]]),
        (
            "( ( ( git push --force ) ) )",
            vec![vec!["git", "push", "--force"]],
        ),
        (
            "( (git push --force) )",
            vec![vec!["git", "push", "--force"]],
        ),
        (
            "( ( git push --force ) ) && go test",
            vec![vec!["git", "push", "--force"], vec!["go", "test"]],
        ),
        (
            "( (echo a); (echo b) )",
            vec![vec!["echo", "a"], vec!["echo", "b"]],
        ),
    ] {
        assert_eq!(argvs(&bash(src)), want, "{src:?}");
    }
}

/// An arithmetic command stays one: `((` with no space between is bash's
/// arithmetic, which runs nothing, and one that is no arithmetic is
/// refused, as Go refuses it.
#[test]
fn test_an_arithmetic_command_stays_arithmetic() {
    assert!(argvs(&bash("(( x = 1 ))")).is_empty());
    assert_eq!(argvs(&bash("((x > 1)); go test")), [["go", "test"]]);
    assert!(lower(Shell::Bash, "((git push --force))").is_err());
}

// ---- Mitigation 2: depth (an abort is fail-open) ------------------------

/// What the child process lowers: a shape repeated `n` times.
fn deep(shape: &str, n: usize) -> String {
    match shape {
        "subst" => format!("{}x{}", "echo $(".repeat(n), ")".repeat(n)),
        "dquote" => format!("{}x{}", "\"$(echo ".repeat(n), ")\"".repeat(n)),
        "backquote-free-param" => format!("echo {}x{}", "${a:-".repeat(n), "}".repeat(n)),
        "subshell" => format!("{}git push --force{}", "( ".repeat(n), " )".repeat(n)),
        "group" => format!("{}git push --force{}", "{ ".repeat(n), "; }".repeat(n)),
        "if" => format!(
            "{}git push --force{}",
            "if true; then ".repeat(n),
            "; fi".repeat(n)
        ),
        "while" => format!(
            "{}git push --force{}",
            "while true; do ".repeat(n),
            "; done".repeat(n)
        ),
        "and" => vec!["git push --force"; n].join(" && "),
        "pipe" => vec!["git push --force"; n].join(" | "),
        "sequence" => vec!["git push --force"; n].join("; "),
        "test" => format!("[[ {}x{} ]]", "( ".repeat(n), " )".repeat(n)),
        "quoted-closers" => format!("{}x{}", "( echo ')' ".repeat(n), " )".repeat(n)),
        other => panic!("no shape {other}"),
    }
}

/// The child: lowers the shape it is given, prints what became of it and
/// the limit that refused it, and exits; a stack overflow would abort it, which the
/// parent sees.
#[test]
fn child_lowers_a_deep_command_line() {
    let (Some(shape), Some(n)) = (
        std::env::var_os("POSIX_FRONTEND_CHILD_SHAPE"),
        std::env::var_os("POSIX_FRONTEND_CHILD_N"),
    ) else {
        return;
    };
    let src = deep(
        shape.to_str().expect("a shape"),
        n.to_str().and_then(|n| n.parse().ok()).expect("a count"),
    );
    match lower(Shell::Bash, &src) {
        Ok(script) => println!("child: lowered {} commands", script.commands().len()),
        Err(failure) => {
            let limit = failure
                .reason
                .args()
                .into_iter()
                .find_map(|(name, arg)| match (name, arg) {
                    ("limit", Arg::Str(n)) => Some(n),
                    _ => None,
                })
                .unwrap_or_default();
            println!("child: refused {} limit={limit}", failure.reason.code());
        }
    }
}

/// What a child run printed, and whether it exited cleanly.
struct Child {
    ok: bool,
    outcome: String,
}

/// The test binary run again as the child, lowering `n` of `shape`.
fn run_child(shape: &str, n: usize) -> Child {
    let name = format!(
        "{}::child_lowers_a_deep_command_line",
        module_path!()
            .split_once("::")
            .map_or(module_path!(), |(_, rest)| rest)
    );
    let output = Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", &name, "--nocapture", "--test-threads=1"])
        .env("POSIX_FRONTEND_CHILD_SHAPE", shape)
        .env("POSIX_FRONTEND_CHILD_N", n.to_string())
        .output()
        .expect("the child runs");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout
        .lines()
        .find_map(|l| l.split_once("child: ").map(|(_, outcome)| outcome))
        .unwrap_or_else(|| {
            panic!(
                "{shape} x{n}: the child printed no outcome (status {:?}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr)
            )
        })
        .to_string();
    let outcome = line;
    Child {
        ok: output.status.success(),
        outcome: outcome.to_string(),
    }
}

/// What refuses each shape at 100k: the expansion count for the shapes
/// made of expansions (counted before the tokenizer runs), the structural
/// depth for the compound commands (counted on the tokens before brush's
/// parser runs). Both are counts of the text, so what refuses is the same
/// on any machine at any load.
fn refused_by(shape: &str) -> String {
    match shape {
        "subst" | "dquote" | "backquote-free-param" => {
            format!("refused posix-frontend-too-many-expansions limit={EXPANSION_LIMIT}")
        }
        _ => format!("refused posix-frontend-too-deep limit={NESTING_LIMIT}"),
    }
}

/// 100k-deep nesting of every kind brush recurses on is refused by its
/// depth or expansion limit, and the process never aborts. No time is
/// judged: the limits are counts of the text, so a refusal is the limit's.
#[test]
fn test_100k_deep_nesting_is_refused_by_its_limit_without_aborting() {
    for shape in [
        "subst",
        "dquote",
        "backquote-free-param",
        "subshell",
        "group",
        "if",
        "while",
        "test",
        "quoted-closers",
    ] {
        let child = run_child(shape, 100_000);
        assert!(child.ok, "{shape}: the child did not exit cleanly");
        assert_eq!(child.outcome, refused_by(shape), "{shape}");
    }
}

/// A long flat command line is no nesting: 100k `&&`, `|` or `;` links
/// lower whole, as Go lowers them, and the process never aborts.
#[test]
fn test_100k_long_flat_command_lines_lower_without_aborting() {
    // No time is judged here, so the three run at once.
    let shapes = ["and", "pipe", "sequence"];
    let children: Vec<Child> = std::thread::scope(|scope| {
        let running: Vec<_> = shapes
            .iter()
            .map(|shape| scope.spawn(move || run_child(shape, 100_000)))
            .collect();
        running
            .into_iter()
            .map(|r| r.join().expect("the child's runner"))
            .collect()
    });
    for (shape, child) in shapes.iter().zip(children) {
        assert!(child.ok, "{shape}: the child did not exit cleanly");
        assert_eq!(child.outcome, "lowered 100000 commands", "{shape}");
    }
}

/// At the limit the nesting lowers (the stack it is lowered on holds it),
/// one past it is refused; and the most expansions accepted, nested, do
/// not exhaust the stack either.
#[test]
fn test_nesting_at_the_limit_lowers_and_past_it_is_refused() {
    for shape in ["subshell", "group", "if", "subst", "dquote"] {
        let at = run_child(shape, NESTING_LIMIT);
        assert!(
            at.ok,
            "{shape} at the limit: the child did not exit cleanly"
        );
        assert!(
            at.outcome.starts_with("lowered "),
            "{shape}: {}",
            at.outcome
        );
        let past = run_child(shape, NESTING_LIMIT + 1);
        assert!(
            past.ok,
            "{shape} past the limit: the child did not exit cleanly"
        );
        assert_eq!(
            past.outcome,
            format!("refused posix-frontend-too-deep limit={NESTING_LIMIT}"),
            "{shape}"
        );
    }
    let most = run_child("subst", EXPANSION_LIMIT);
    assert!(
        most.ok,
        "{EXPANSION_LIMIT} nested expansions: the child did not exit cleanly"
    );
    assert_eq!(
        most.outcome,
        format!("refused posix-frontend-too-deep limit={NESTING_LIMIT}")
    );
    let past = run_child("subst", EXPANSION_LIMIT + 1);
    assert!(past.ok);
    assert_eq!(
        past.outcome,
        format!("refused posix-frontend-too-many-expansions limit={EXPANSION_LIMIT}")
    );
}

/// Expansions side by side are no nesting: as many as the limit lower.
#[test]
fn test_expansions_side_by_side_lower_up_to_the_limit() {
    let src = |n: usize| format!("echo {}", "$(go test) ".repeat(n));
    let script = bash(&src(EXPANSION_LIMIT));
    assert_eq!(script.commands().len(), EXPANSION_LIMIT + 1);
    let failure = lower(Shell::Bash, &src(EXPANSION_LIMIT + 1)).expect_err("too many");
    assert_eq!(failure.reason.code(), "posix-frontend-too-many-expansions");
}

// ---- Mitigation 3: zsh and mksh parse as bash (L4) ----------------------

/// Ruling L4 (a): zsh and mksh are parsed as bash, each script stamped
/// with the asked dialect; their own syntax is a parse failure, which
/// on_parse_error decides.
#[test]
fn test_zsh_and_mksh_parse_as_bash() {
    for src in [
        "git push --force && go test",
        "x=git; $x push --force",
        "echo $(go test) | tee log",
        "cmd=(git push); \"${cmd[@]}\"",
    ] {
        let as_bash = ir(&bash(src));
        for shell in [Shell::Zsh, Shell::Mksh] {
            let script =
                lower(shell, src).unwrap_or_else(|e| panic!("{shell} {src:?}: {}", e.reason));
            assert_eq!(script.shell, shell);
            assert_eq!(ir(&script), as_bash, "{shell} {src:?}");
        }
    }
    for shell in [Shell::Zsh, Shell::Mksh] {
        let failure = lower(shell, "echo ${(U)x}").expect_err("zsh's own syntax");
        assert_eq!(failure.reason.code(), "posix-frontend-syntax");
    }
}

// ---- The three gaps Go has, closed (plan §0) ----------------------------

/// A declaration's assignments are seen by later commands.
#[test]
fn test_declaration_assignments_are_seen() {
    for src in [
        "export X=git; $X push --force",
        "declare X=git; $X push --force",
        "local X=git; $X push --force",
        "typeset X=git; $X push --force",
        "readonly X=git; $X push --force",
        "export X=git Y=push; $X $Y --force",
    ] {
        assert!(runs(&bash(src), &["git", "push", "--force"]), "{src:?}");
    }
}

/// A here-doc body's substitutions are captured as nested scripts; a
/// quoted delimiter's body is literal, so it has none.
#[test]
fn test_here_doc_bodies_are_captured() {
    for src in [
        "cat <<EOF\nhello $(git push --force)\nEOF",
        "cat <<EOF\nhello `git push --force`\nEOF",
        "cat <<-EOF\n\t$(git push --force)\n\tEOF",
        "cat <<EOF\n${X:-$(git push --force)}\nEOF",
        "cat <<EOF; git status\n$(git push --force)\nEOF",
    ] {
        assert!(runs(&bash(src), &["git", "push", "--force"]), "{src:?}");
    }
    for src in [
        "cat <<'EOF'\n$(git push --force)\nEOF",
        "cat <<\"EOF\"\n$(git push --force)\nEOF",
    ] {
        assert_eq!(argvs(&bash(src)), [["cat"]], "{src:?}");
    }
    // The redirect itself is Go's: the delimiter, quotes removed.
    let script = bash("cat <<EOF\n$(go test)\nEOF");
    assert_eq!(
        script.commands()[0].redirects,
        [Redirect {
            op: "<<".to_string(),
            target: "EOF".to_string()
        }]
    );
}

/// An array's elements expand.
#[test]
fn test_arrays_expand() {
    for src in [
        "cmd=(git push --force); \"${cmd[@]}\"",
        "cmd=(git push --force); ${cmd[@]}",
        "cmd=(git push --force); ${cmd[*]}",
        "cmd=(git push --force); ${cmd[0]} ${cmd[1]} ${cmd[2]}",
        "cmd=(git); cmd+=(push --force); \"${cmd[@]}\"",
        "declare -a cmd=(git push --force); \"${cmd[@]}\"",
        "local -a cmd=(git push --force); \"${cmd[@]}\"",
        "cmd=(git 'push' \"--force\"); \"${cmd[@]}\"",
        "p=git; cmd=($p push --force); \"${cmd[@]}\"",
        "cmd=([0]=git [2]=--force [1]=push); \"${cmd[@]}\"",
    ] {
        assert_eq!(
            argvs(&bash(src)).last().map(Vec::as_slice),
            Some(&["git", "push", "--force"].map(String::from)[..]),
            "{src:?}"
        );
    }
    assert_eq!(
        argvs(&bash("cmd=(git push --force); echo ${#cmd[@]}"))
            .last()
            .unwrap(),
        &["echo", "3"]
    );
    assert_eq!(
        argvs(&bash("cmd=(git push --force); $cmd")).last().unwrap(),
        &["git"]
    );
    assert_eq!(
        argvs(&bash("cmd=(\"git push\"); \"${cmd[@]}\""))
            .last()
            .unwrap(),
        &["git push"]
    );
    assert_eq!(
        argvs(&bash("cmd=(); \"${cmd[@]}\" go test"))
            .last()
            .unwrap(),
        &["go", "test"]
    );
}

// ---- The Rust-only regressions closed (L3 (a)) --------------------------

/// A custom IFS splits as it does in Go.
#[test]
fn test_a_custom_ifs_splits_words() {
    for src in [
        "IFS=,; x=git,push,--force; $x",
        "IFS=: x=git:push:--force; $x",
        "IFS=', '; x='git, push, --force'; $x",
    ] {
        assert_eq!(
            argvs(&bash(src)).last().unwrap(),
            &["git", "push", "--force"],
            "{src:?}"
        );
    }
}

/// Brace expansion happens before quote removal, so quoted parts expand
/// too.
#[test]
fn test_braces_expand_around_quoted_parts() {
    for src in [
        "{\"git\",push,--force}",
        "{'git',push,--force}",
        "{git,\"push\"} --force",
    ] {
        assert_eq!(argvs(&bash(src)), [["git", "push", "--force"]], "{src:?}");
    }
    assert_eq!(argvs(&bash("echo a{\"b\",c}d")), [["echo", "abd", "acd"]]);
}

/// How long lowering `src` takes under `env`, once warmed up: the bound
/// judges the work, not the first call's set-up.
fn timed(env: &Env, src: &str) -> (Result<Script, guard_ports::ParseFailure>, Duration) {
    let _ = lower_in(env.clone(), src);
    let started = Instant::now();
    let result = lower_in(env.clone(), src);
    (result, started.elapsed())
}

/// Pattern trimming is linear: the backtracking stall the spike had (9 s
/// on 40 characters) finishes under the bound, with Go's answer.
#[test]
fn test_pattern_trimming_does_not_stall() {
    let x = "a".repeat(40);
    let (script, took) = timed(
        &Env::fixture().with("x", &x),
        "echo ${x#*a*a*a*a*a*a*a*a*b}",
    );
    assert!(took < STALL_BOUND, "{took:?}");
    assert_eq!(
        argvs(&script.expect("parses")),
        [vec!["echo".to_string(), x]]
    );

    let big = "a".repeat(1_000_000);
    let (script, took) = timed(&Env::fixture().with("x", &big), "echo ${x#*b} ${x%%a*}");
    assert!(took < STALL_BOUND, "{took:?}");
    assert_eq!(
        argvs(&script.expect("parses")),
        [vec!["echo".to_string(), big]]
    );
}

/// No expanded value grows past the cap: one that would takes Go's
/// literal fallback, and a doubling never runs away.
#[test]
fn test_the_expanded_value_cap_is_enforced() {
    let half = "b".repeat(VALUE_LIMIT / 2 + 1);
    let script = lower_in(
        Env::fixture().with("BIG", &half),
        "git push $BIG$BIG --force",
    )
    .expect("parses");
    assert_eq!(argvs(&script), [["git", "push", "--force"]]);

    let doubling = format!("x=ab{}; echo $x", "; x=$x$x".repeat(40));
    let (script, took) = timed(&Env::fixture(), &doubling);
    assert!(took < STALL_BOUND * 20, "{took:?}");
    let script = script.expect("parses");
    for command in script.commands() {
        for a in &command.assignments {
            assert!(a.value.len() <= VALUE_LIMIT, "{} bytes", a.value.len());
        }
        assert!(command.argv.iter().map(String::len).sum::<usize>() <= VALUE_LIMIT);
    }

    let braces = format!("echo {}", "{a,b}".repeat(30));
    let (script, took) = timed(&Env::fixture(), &braces);
    assert!(took < STALL_BOUND * 20, "{took:?}");
    let script = script.expect("parses");
    assert!(
        script.commands()[0]
            .argv
            .iter()
            .map(String::len)
            .sum::<usize>()
            <= VALUE_LIMIT
    );
}

// ---- Never executes ------------------------------------------------------

/// No substitution is ever run: each body is captured as a nested script
/// and expands to empty, and a canary that would create a file if anything
/// ran it creates none.
#[test]
fn test_no_substitution_is_ever_executed() {
    let fs = file_system::Rooted::temp().expect("a temporary directory");
    let canary = fs.root().join("canary");
    let path = canary.display().to_string();
    let touch = ["touch", path.as_str()];
    for (src, outer) in [
        (format!("echo $(touch {path})"), vec!["echo"]),
        (format!("echo `touch {path}`"), vec!["echo"]),
        (format!("cat <(touch {path})"), vec!["cat"]),
        (format!("tee >(touch {path})"), vec!["tee"]),
        (format!("x=${{y:=$(touch {path})}}; echo $x"), vec!["echo"]),
        (format!("echo $(( $(touch {path}) ))"), vec!["echo", "0"]),
        (format!("cat <<EOF\n$(touch {path})\nEOF"), vec!["cat"]),
        (
            format!("echo \"$(touch {path})\" go"),
            vec!["echo", "", "go"],
        ),
        (format!("for i in $(touch {path}); do :; done"), vec![":"]),
        (format!("echo $(sh -c 'touch {path}')"), vec!["echo"]),
    ] {
        let script = bash(&src);
        assert!(
            runs(&script, &touch) || runs(&script, &["sh", "-c", &format!("touch {path}")]),
            "{src:?}: the body was not captured"
        );
        assert!(
            argvs(&script).contains(&outer.iter().map(|s| s.to_string()).collect()),
            "{src:?}: {:?}",
            argvs(&script)
        );
    }
    let disk =
        file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR"))).expect("the disk");
    assert_eq!(
        file_system::Fs::read_dir(&disk, fs.root())
            .expect("the directory")
            .len(),
        0,
        "something ran a canary"
    );
}

// ---- No panics -----------------------------------------------------------

/// A mutation fuzz pass over the corpus (the spike's `--fuzz`): no input
/// makes the frontend panic; a fault would be an `internal` refusal.
#[test]
fn test_no_mutant_of_the_corpus_panics() {
    let corpus = case_sources();
    let alphabet = [
        "$(", ")", "`", "\"", "'", "\\", "{", "}", "(", "((", "))", "[[", "]]", "<<", "EOF\n",
        "\n", ";", "&", "|", "${", "<(", "$'", "=", " ", "#", "~", "!", "*", "$((", "${x:-", "<<<",
        ">&", "\u{0}", "\u{e9}", "\r", "@(", "[@]", "${#", "${!", "%%", "##", "//",
    ];
    let mut rng = Rng::new();
    let mut faults = Vec::new();
    for _ in 0..20_000 {
        let mut s: Vec<char> = corpus[rng.below(corpus.len())].chars().collect();
        for _ in 0..=rng.below(4) {
            let at = rng.below(s.len() + 1);
            match rng.below(3) {
                0 => {
                    let insert = alphabet[rng.below(alphabet.len())];
                    for (k, c) in insert.chars().enumerate() {
                        s.insert(at + k, c);
                    }
                }
                1 if at < s.len() => {
                    s.remove(at);
                }
                _ => s.truncate(at),
            }
        }
        let src: String = s.into_iter().collect();
        for shell in [Shell::Sh, Shell::Bash] {
            if let Err(failure) = lower(shell, &src) {
                if failure.reason.code() == "posix-frontend-internal" {
                    faults.push(format!("{shell} {src:?}: {}", failure.reason));
                }
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A fault inside the lowering is a refusal Go's recover boundary words,
/// never a crash of the hook.
#[test]
fn test_a_fault_is_a_refusal_not_a_crash() {
    let mut env = Env::fixture();
    env.faulty = Some("BOOM".to_string());
    let failure = PosixFrontend::new(env)
        .parse(Shell::Mksh, "echo $BOOM")
        .expect_err("a fault");
    assert_eq!(failure.reason.code(), "posix-frontend-internal");
    assert_eq!(failure.salvaged.shell, Shell::Mksh);
    assert!(failure.salvaged.pipelines.is_empty());
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    assert_eq!(
        catalog.message(failure.reason.as_ref()),
        "internal error lowering mksh command: a fault looking up BOOM"
    );
}

// ---- Unresolvable words (Go's unresolved_test.go) ------------------------

/// An unset variable in program position vanishes, and the argument after
/// it becomes argv[0]: the command is what the shorter line gives.
#[test]
fn test_an_unresolvable_word_is_erased_without_a_trace() {
    let erased = bash("$LTK_DEFINITELY_UNSET push --force");
    let typed = bash("push --force");
    assert_eq!(erased.commands()[0].program(), "push");
    assert_eq!(erased.commands(), typed.commands());
}

/// The literal fallback's argv is indistinguishable from a resolved one.
#[test]
fn test_a_degraded_fallback_argv_is_unmarked() {
    let guessed = bash("git \"push\" \"--force\" ${NOPE:?}");
    assert_eq!(argvs(&guessed), [["git", "push", "--force"]]);
    assert_eq!(guessed.commands(), bash("git push --force").commands());
}

/// Positional and special parameters, and command output, expand to
/// empty.
#[test]
fn test_unknowable_values_expand_to_empty() {
    for src in [
        "$1 push --force",
        "$? push --force",
        "$# $$ $! $- $0 push --force",
        "${10} push --force",
    ] {
        assert_eq!(argvs(&bash(src)), [["push", "--force"]], "{src:?}");
    }
    let script = bash("$(date) push --force");
    assert_eq!(script.commands()[0].argv, ["push", "--force"]);
    assert_eq!(programs(&script), ["push", "date"]);
}

// ---- Go's shell tests, ported --------------------------------------------

/// Every branch of Go's lowerCmd (lowercmd_arms_test.go).
#[test]
fn test_lower_cmd_arms() {
    for (src, want) in [
        ("> out.txt", vec![""]),
        ("git push", vec!["git"]),
        ("git log | grep x", vec!["git", "grep"]),
        ("a && b", vec!["a", "b"]),
        ("a || b", vec!["a", "b"]),
        ("a ; b", vec!["a", "b"]),
        ("{ a; b; }", vec!["a", "b"]),
        ("( a; b )", vec!["a", "b"]),
        ("if a; then b; else c; fi", vec!["a", "b", "c"]),
        ("for i in 1 2; do b; done", vec!["b"]),
        ("while a; do b; done", vec!["a", "b"]),
        ("case $x in y) a;; esac", vec!["a"]),
        ("f() { a; }", vec!["a"]),
    ] {
        assert_eq!(programs(&bash(src)), want, "{src:?}");
    }
}

#[test]
fn test_a_bare_redirect_keeps_its_target() {
    let script = bash("> out.txt");
    assert_eq!(
        script.commands()[0].redirects,
        [Redirect {
            op: ">".to_string(),
            target: "out.txt".to_string()
        }]
    );
}

/// Substitutions found while expanding a command's words are on the
/// command returned (aliasing_test.go).
#[test]
fn test_expansion_capture_survives_onto_the_command() {
    for src in [
        "echo $(git push --force)",
        "X=$(git push --force) echo hi",
        "echo hi > $(git push --force)",
        "diff <(git push --force) b",
    ] {
        assert!(programs(&bash(src)).contains(&"git".to_string()), "{src:?}");
    }
}

/// A subshell's assignment does not escape it; a brace group's does
/// (scope_test.go).
#[test]
fn test_subshell_assignments_do_not_escape_but_a_groups_do() {
    for src in [
        "x=git; echo $(x=echo); $x push --force",
        "x=git; echo `x=echo`; $x push --force",
        "x=git; ( x=echo ); $x push --force",
        "{ x=git; }; $x push --force",
    ] {
        assert!(runs(&bash(src), &["git", "push", "--force"]), "{src:?}");
    }
}

/// Variables resolve from the environment, and an in-script assignment
/// wins over it (env_snapshot_test.go).
#[test]
fn test_variables_resolve_from_the_environment_and_the_script() {
    let env = Env::fixture().with("LTK_TEST_PROGRAM", "git");
    let script = lower_in(env, "$LTK_TEST_PROGRAM push --force").expect("parses");
    assert_eq!(script.commands()[0].program(), "git");
    let env = Env::fixture().with("LTK_TEST_PROGRAM", "echo");
    let script =
        lower_in(env, "LTK_TEST_PROGRAM=git; $LTK_TEST_PROGRAM push --force").expect("parses");
    assert!(programs(&script).contains(&"git".to_string()));
}

/// A word's double-quoted parts survive the literal fallback
/// (fallback_test.go).
#[test]
fn test_the_fallback_keeps_double_quoted_words() {
    assert_eq!(
        argvs(&bash("git \"push\" \"--force\" ${NOPE:?}")),
        [["git", "push", "--force"]]
    );
}

/// `~` and `~user` resolve through the environment.
#[test]
fn test_tildes_resolve_through_the_environment() {
    let mut env = Env::fixture();
    env.homes = BTreeMap::from([("ops".to_string(), "/srv/ops".to_string())]);
    let script = lower_in(env, "echo ~ ~/x ~ops/y ~nobody").expect("parses");
    assert_eq!(
        argvs(&script),
        [["echo", "/home/u", "/home/u/x", "/srv/ops/y", "~nobody"]]
    );
}

/// The IR helper writes Go's shape (a check on the comparison itself).
#[test]
fn test_the_ir_shape_is_gos() {
    let script = Script {
        shell: Shell::Bash,
        pipelines: vec![],
    };
    assert_eq!(ir(&script), Value::Array(vec![]));
}
