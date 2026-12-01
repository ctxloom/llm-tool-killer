//! Acceptance: `ltk evaluate` held to Go ltk 0.7's bytes. Each case of
//! guard-cli's fixtures/go/evaluate.jsonl (recorded from Go by
//! scripts/go-evaluate-record.py: a project tree, the arguments, and for each
//! of its runs the payload and Go's stdout, stderr and exit) is replayed over
//! the binary's own composition (`run`), on the real filesystem, with a clock
//! the test fixes and the payload fed in: stdout, stderr and exit code must
//! equal Go's byte for byte, and so must the state file confirm-by-repeat
//! leaves. What is a third party's own words (a JSON decoder's syntax error,
//! the operating system's account of a failed read, a parser's) is compared
//! up to where those words begin, and a case that is such a detail lists
//! itself in `DETAIL_FROM`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::Write;
use std::path::Path;

use file_system::Fs;
use guard_cli::{Context, Stdout};

use super::super::{catalog, run, Surroundings};
use super::Temp;

/// The unix second every replay runs at: the recording's `<now+K>` tokens are
/// this plus K.
const NOW: i64 = 1_800_000_000;

#[derive(serde::Deserialize, Debug, Clone)]
struct Step {
    stdin: String,
    stdout: String,
    stderr: String,
    code: u8,
}

#[derive(serde::Deserialize, Debug)]
struct State {
    path: String,
    bytes: String,
}

#[derive(serde::Deserialize, Debug)]
struct Case {
    name: String,
    files: BTreeMap<String, String>,
    dirs: Vec<String>,
    cwd: String,
    args: Vec<String>,
    steps: Vec<Step>,
    state: Option<State>,
    left: Vec<String>,
    home_left: Vec<String>,
}

fn recorded() -> Vec<Case> {
    include_str!("../../../../adapters/driving/guard-cli/fixtures/go/evaluate.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect()
}

/// `<now+K>` and `<now-K>` as seconds.
fn tokens(text: &str, now: i64) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("<now") {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 4..];
        let end = tail.find('>').expect("a token's end");
        let offset: i64 = tail[..end].parse().expect("a token's offset");
        out.push_str(&(now + offset).to_string());
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

struct Fixed(i64);

impl guard_ports::Clock for Fixed {
    fn now_seconds(&self) -> u64 {
        u64::try_from(self.0).unwrap_or_default()
    }
}

/// The payload of one run.
struct Canned(String);

impl guard_ports::HookInput for Canned {
    fn read(&self) -> std::io::Result<Vec<u8>> {
        Ok(self.0.clone().into_bytes())
    }
}

/// The environment of `env -i`: nothing.
struct Bare;

impl guard_ports::Environment for Bare {
    fn var(&self, _name: &str) -> Option<String> {
        None
    }

    fn home_of(&self, _user: &str) -> Option<String> {
        None
    }
}

/// What a run wrote.
#[derive(Debug, PartialEq, Eq)]
struct Wrote {
    stdout: String,
    stderr: String,
    code: u8,
}

/// The project of `case` on disk, as Go's run found it.
fn build(case: &Case, root: &Path, now: i64) {
    let fs = file_system::Os::new(os::host(), root).expect("the temporary root");
    for dir in &case.dirs {
        fs.create_dir_all(&root.join(dir), os::Mode::DIR)
            .expect("a directory");
    }
    for (rel, text) in &case.files {
        let path = root.join(rel);
        fs.create_dir_all(path.parent().expect("a parent"), os::Mode::DIR)
            .expect("a directory");
        fs.write_atomic(
            &path,
            tokens(text, now).as_bytes(),
            file_system::Perms::Exact(os::Mode::FILE),
        )
        .expect("a file");
    }
    fs.create_dir_all(&root.join(&case.cwd), os::Mode::DIR)
        .expect("the working directory");
}

/// One run of `ltk evaluate <args>` in `cwd`, `stdin` on its input.
fn evaluate(cwd: &Path, args: &[String], stdin: &str, now: i64) -> Wrote {
    let catalog = catalog().expect("the catalog");
    let fs = file_system::Os::new(os::host(), cwd).expect("the working directory");
    let clock = Fixed(now);
    let input = Canned(stdin.to_string());
    let surroundings = Surroundings {
        context: Context {
            program: "ltk",
            version: env!("CARGO_PKG_VERSION"),
            lock_protocol: file_lock::LOCK_PROTOCOL,
            stdout: Stdout::Redirected,
        },
        fs,
        environment: &Bare,
        clock: &clock,
        input: &input,
    };
    let argv: Vec<OsString> = ["ltk", "evaluate"]
        .into_iter()
        .map(OsString::from)
        .chain(args.iter().map(OsString::from))
        .collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(argv, &surroundings, &catalog, &mut out, &mut err);
    out.flush().expect("a buffer");
    Wrote {
        stdout: String::from_utf8_lossy(&out).into_owned(),
        stderr: String::from_utf8_lossy(&err).into_owned(),
        code,
    }
}

/// Where a case's output is a third party's own words from: the marker
/// before them. Everything up to it must equal Go's, and both must have it.
/// The decoder of a payload that is no JSON, the system's account of a
/// config it cannot read, a YAML parser's, the shell parser's.
fn detail_from(name: &str) -> Option<&'static str> {
    match name {
        "payload-not-json"
        | "payload-empty"
        | "payload-truncated"
        | "payload-leading-bom"
        | "payload-trailing-garbage" => Some("is denying this action: "),
        "config-named-missing"
        | "config-named-is-a-directory"
        | "config-broken-yaml-key"
        | "config-unstamped-refused"
        | "config-newer-schema"
        | "config-empty-file" => Some("until the config is fixed: "),
        "config-on-parse-error-deny-unparseable"
        | "allow-unparseable-on-parse-error-allow"
        | "allow-nested-unparseable" => Some("analyze"),
        "submodules-unreadable-gitmodules" => Some("is fixed: "),
        "confirm-corrupt-state-file"
        | "confirm-corrupt-state-then-repeat"
        | "confirm-state-dir-unwritable" => Some("confirm-by-repeat state ("),
        _ => None,
    }
}

/// The text of `reason` (the deny's, else the whole) up to `marker`.
fn up_to<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    text.find(marker).map(|at| &text[..at + marker.len()])
}

/// Whether `got` is `want`, but for a third party's words after `marker`.
fn same_up_to(want: &str, got: &str, marker: &str) -> bool {
    match (up_to(want, marker), up_to(got, marker)) {
        (Some(w), Some(g)) => w == g,
        _ => false,
    }
}

/// The cases where Rust reads a config Go refuses, by the owner's ruling
/// that old shapes migrate forward (an unstamped file, an empty one, a
/// scalar `match.command`): the hook decides under it instead of denying
/// everything. Listed in fixtures/divergences.yaml under `evaluates`.
fn accepts_instead(name: &str) -> bool {
    matches!(
        name,
        "config-removed-form" | "config-unstamped-refused" | "config-empty-file"
    )
}

/// How a step answered against Go's.
#[derive(Debug, PartialEq, Eq)]
enum Against {
    Same,
    /// Different only in a third party's words after the marker.
    Detail,
    /// Different in a way the case's divergence does not account for.
    Different(String),
}

fn against(case: &Case, step: &Step, root: &str, got: &Wrote) -> Against {
    let want = Wrote {
        stdout: step.stdout.replace("{root}", root),
        stderr: step.stderr.replace("{root}", root),
        code: step.code,
    };
    if want == *got {
        return Against::Same;
    }
    let shown = || {
        format!(
            "{}: stdin {:?}\n   Go   : {:?} / {:?} / {}\n   here : {:?} / {:?} / {}",
            case.name,
            step.stdin,
            want.stdout,
            want.stderr,
            want.code,
            got.stdout,
            got.stderr,
            got.code
        )
    };
    if want.code == got.code {
        if let Some(marker) = detail_from(&case.name) {
            let streams = |w: &Wrote| format!("{}\u{0}{}", w.stdout, w.stderr);
            let (w, g) = (streams(&want), streams(got));
            if (w.contains(marker) || g.contains(marker)) && same_up_to(&w, &g, marker) {
                return Against::Detail;
            }
        }
    }
    Against::Different(shown())
}

/// The engine Go's recorded run calls unknown by the name `opencode`, which
/// this binary answers: the case is replayed under a name no engine has, and
/// Go's answer read with it.
const UNKNOWN_FOR_GO: &str = "emacs";

/// The arguments of a recorded run and Go's answer to it, as this binary is
/// run and held to: the one unknown engine of Go's that this binary knows is
/// renamed in both.
fn as_ours(case: &Case, step: &Step) -> (Vec<String>, Step) {
    let args = case
        .args
        .iter()
        .map(|arg| {
            if arg == "opencode" {
                UNKNOWN_FOR_GO.to_string()
            } else {
                arg.clone()
            }
        })
        .collect();
    let quoted = |name: &str| format!("\\\"{name}\\\"");
    let step = Step {
        stdout: step
            .stdout
            .replace(&quoted("opencode"), &quoted(UNKNOWN_FOR_GO)),
        stderr: guard_cli::parity::as_ours_note(&step.stderr),
        ..step.clone()
    };
    (args, step)
}

fn replay(case: &Case, listed: &BTreeSet<String>) -> Vec<String> {
    let temp = Temp::new();
    let root = temp.path();
    build(case, root, NOW);
    let mut wrong = Vec::new();
    let root_text = root.display().to_string();
    let mut answers = Vec::new();
    for step in &case.steps {
        let (args, step) = as_ours(case, step);
        let got = evaluate(&root.join(&case.cwd), &args, &step.stdin, NOW);
        answers.push((against(case, &step, &root_text, &got), got));
    }
    let divergent = listed.contains(&case.name);
    let accepts = accepts_instead(&case.name);
    let detail_only = answers.iter().any(|(a, _)| *a == Against::Detail);
    if divergent && !accepts && !detail_only {
        wrong.push(format!(
            "{}: listed as a divergence, answers as Go does",
            case.name
        ));
    }
    for (answer, got) in &answers {
        match answer {
            Against::Same => {}
            Against::Detail if divergent && !accepts => {}
            Against::Detail => wrong.push(format!(
                "{}: differs from Go in a third party's words, and no divergence lists it",
                case.name
            )),
            Against::Different(_) if accepts && divergent => {
                // Allowed under the config Go refuses.
                if !got.stdout.is_empty() || got.code != 0 {
                    wrong.push(format!(
                        "{}: should allow, said {:?}",
                        case.name, got.stdout
                    ));
                }
            }
            Against::Different(why) => wrong.push(why.clone()),
        }
    }
    if accepts && !divergent {
        wrong.push(format!(
            "{}: reads a config Go refuses, and no divergence lists it",
            case.name
        ));
    }
    // The state file confirm-by-repeat leaves, byte for byte, where Go left
    // one; and none where Go left none.
    let fs = file_system::Os::new(os::host(), root).expect("the root");
    match &case.state {
        Some(state) => {
            let want = tokens(&state.bytes, NOW);
            match fs.read_to_string(&root.join(&state.path)) {
                Ok(got) if got == want => {}
                Ok(got) => wrong.push(format!(
                    "{}: state {}\n   Go   : {want:?}\n   here : {got:?}",
                    case.name, state.path
                )),
                Err(e) => wrong.push(format!("{}: no state at {}: {e}", case.name, state.path)),
            }
        }
        None => {
            for rel in [
                ".ltk/state.json",
                "conf/.ltk/state.json",
                ".config/.ltk/state.json",
            ] {
                let there = fs
                    .metadata(&root.join(rel))
                    .is_ok_and(|m| m.kind == file_system::Kind::File && m.len > 0);
                if there {
                    wrong.push(format!("{}: Go left no {rel}, here is one", case.name));
                }
            }
        }
    }
    // Nothing else is left in the project: Go's files, and no more (the
    // state file is what the lock is taken on, so it is the same one).
    let mut left: Vec<String> = Vec::new();
    walk(&fs, root, root, &mut left);
    left.sort();
    let mut want_left = case.left.clone();
    want_left.retain(|f| !f.ends_with("state.json") || case.state.is_some());
    if let Some(state) = &case.state {
        if !want_left.contains(&state.path) {
            want_left.push(state.path.clone());
        }
    }
    want_left.sort();
    // The empty state file taking a lock makes is no state: ignored where Go
    // left none.
    left.retain(|f| {
        !(f.ends_with("state.json")
            && case.state.is_none()
            && fs.metadata(&root.join(f)).is_ok_and(|m| m.len == 0))
    });
    if left != want_left {
        wrong.push(format!(
            "{}: files left\n   Go   : {want_left:?}\n   here : {left:?}",
            case.name
        ));
    }
    assert_eq!(case.home_left, Vec::<String>::new(), "Go wrote to HOME");
    wrong
}

fn walk(fs: &dyn Fs, root: &Path, dir: &Path, into: &mut Vec<String>) {
    for entry in fs.read_dir(dir).expect("a directory") {
        let path = dir.join(&entry.name);
        if entry.kind == file_system::Kind::Dir {
            walk(fs, root, &path, into);
        } else {
            into.push(
                path.strip_prefix(root)
                    .expect("under the root")
                    .display()
                    .to_string(),
            );
        }
    }
}

#[test]
fn test_evaluate_answers_as_go_does_for_every_recorded_case() {
    let cases = recorded();
    assert!(cases.len() > 100, "the corpus is there");
    let listed: BTreeSet<String> = guard_cli::parity::divergences()
        .into_iter()
        .flat_map(|d| d.evaluates)
        .collect();
    for name in &listed {
        assert!(
            cases.iter().any(|c| &c.name == name),
            "{name}: listed, not recorded"
        );
    }
    let mut wrong = Vec::new();
    for case in &cases {
        wrong.extend(replay(case, &listed));
    }
    assert!(
        wrong.is_empty(),
        "{} of {} cases differ from Go:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

// ---- the real binary: streams, exits and what a run leaves --------------------

use std::process::{Command, Stdio};

use super::{binary, Isolated};

/// What `ltk evaluate` did as a process, its two streams' read ends handed
/// back (or dropped first, to break them) and the payload written only once
/// that is done: the child blocks on reading stdin, so whatever the test did
/// to its pipes is in place before it writes anything. No timing is
/// involved.
struct Process {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn spawn(
    project: &Path,
    home: &Path,
    payload: &str,
    keep_stdout: bool,
    keep_stderr: bool,
) -> Process {
    use std::io::Read;
    let mut child = Command::new(binary())
        .arg("evaluate")
        .current_dir(project)
        .isolated(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("ltk runs");
    // A stream not kept has its read end closed here, before the child is
    // given anything to read, so its first write finds nobody there.
    let mut stdout = child.stdout.take().filter(|_| keep_stdout);
    let mut stderr = child.stderr.take().filter(|_| keep_stderr);
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(payload.as_bytes())
        .expect("the payload");
    let mut out = String::new();
    if let Some(stream) = stdout.as_mut() {
        stream.read_to_string(&mut out).expect("stdout");
    }
    let mut err = String::new();
    if let Some(stream) = stderr.as_mut() {
        stream.read_to_string(&mut err).expect("stderr");
    }
    let status = child.wait().expect("ltk ends");
    Process {
        code: status.code(),
        stdout: out,
        stderr: err,
    }
}

const BASH: &str = r#"{"tool_name":"Bash","tool_input":{"command":"git push"}}"#;
const CONFIG: &str = "schema_version: 1\nrules:\n  - id: no-push\n    match: { command: [git, push] }\n    message: \"no pushing\"\n";

/// A project with a config, and a home of its own.
fn project() -> (Temp, Temp) {
    let (project, home) = (Temp::new(), Temp::new());
    let fs = file_system::Os::new(os::host(), project.path()).expect("the project");
    fs.create_dir_all(&project.path().join(".ltk"), os::Mode::DIR)
        .expect("a directory");
    fs.write_atomic(
        &project.path().join(".ltk/config.yaml"),
        CONFIG.as_bytes(),
        file_system::Perms::Exact(os::Mode::FILE),
    )
    .expect("the config");
    (project, home)
}

fn listing(root: &Path) -> Vec<String> {
    let fs = file_system::Os::new(os::host(), root).expect("the root");
    let mut files = Vec::new();
    walk(&fs, root, root, &mut files);
    files.sort();
    files
}

// Every decision exits 0: a deny is its JSON on stdout, an allow nothing.
#[test]
fn test_the_binary_denies_with_json_and_exit_zero_and_allows_silently() {
    let (project, home) = project();
    let denied = spawn(project.path(), home.path(), BASH, true, true);
    assert_eq!(denied.code, Some(0));
    assert_eq!(
        denied.stdout,
        "{\"hookSpecificOutput\":{\"hookEventName\":\"PreToolUse\",\"permissionDecision\":\"deny\",\"permissionDecisionReason\":\"no pushing\"}}"
    );
    assert_eq!(denied.stderr, "");
    let allowed = spawn(
        project.path(),
        home.path(),
        r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#,
        true,
        true,
    );
    assert_eq!(
        (
            allowed.code,
            allowed.stdout.as_str(),
            allowed.stderr.as_str()
        ),
        (Some(0), "", "")
    );
}

// An ordinary hook run, allowed or denied, writes nothing: not HOME, not the
// project (Go's nolog_test: the hook runs before EVERY command an agent
// issues, and nearly all of them have nothing to record).
#[test]
fn test_a_hook_run_that_arms_nothing_writes_nothing() {
    let (project, home) = project();
    let before = listing(project.path());
    for payload in [
        BASH,
        r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#,
        r#"{"tool_name":"Strange","tool_input":{}}"#,
        "not json",
    ] {
        spawn(project.path(), home.path(), payload, true, true);
    }
    assert_eq!(listing(project.path()), before, "the project is as it was");
    assert_eq!(
        listing(home.path()),
        Vec::<String>::new(),
        "HOME is as it was"
    );
}

// stdout carries the decision: one that cannot be delivered (the reader has
// gone) is the one error, exit 32 (the family's failed), said on stderr.
#[test]
fn test_a_decision_that_cannot_be_delivered_exits_failed() {
    let (project, home) = project();
    let lost = spawn(project.path(), home.path(), BASH, false, true);
    assert_eq!(lost.code, Some(32));
    assert!(
        lost.stderr.contains("guard-cli-decision-not-written"),
        "{}",
        lost.stderr
    );
}

// stderr carries a diagnostic and nothing else: a reader that has gone never
// changes the exit, which a host would read as an allow.
#[test]
fn test_a_lost_diagnostic_never_changes_the_binarys_exit() {
    let (project, home) = project();
    // No config here, so the allow's note (nothing is gated) is written to
    // the stderr nobody reads.
    let bare = Temp::new();
    let note_lost = spawn(
        bare.path(),
        home.path(),
        r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#,
        true,
        false,
    );
    assert_eq!(note_lost.code, Some(0));
    // And a deny's decision is delivered whatever becomes of stderr.
    let denied = spawn(project.path(), home.path(), BASH, true, false);
    assert_eq!(denied.code, Some(0));
    assert!(denied.stdout.contains("\"permissionDecision\":\"deny\""));
}
