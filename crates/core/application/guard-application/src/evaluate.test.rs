//! The hook held to Go's `evaluate_test.go`, `ungated_remedy_test.go`,
//! `evaluate_hookwire_test.go` and `state/confirm_test.go`: every fail-closed
//! path a deny, the decisions, and confirm-by-repeat over an injected clock
//! and an in-memory store. The bytes against Go's own are the binary's
//! corpus; the store's against Go's, confirm-store's.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Mutex;

use coded_diagnostic::Diagnostic;
use command_graph::Shell;
use command_rules::Config;
use confirm_policy::Band;
use guard_ports::config::{Loaded, RulesSource, Submodules, Unloaded, Words};
use guard_ports::{
    Change, Clock, ConfirmStore, ConfirmStores, Denied, Environment, Frontend, HookEngine,
    NoWrappers, Request,
};
use posix_frontend::PosixFrontend;
use presentation::Catalog;

use super::{state_path, Hook, HookOutput, HookRequest};

struct Said(Catalog);

impl Words for Said {
    fn message(&self, d: &dyn Diagnostic) -> String {
        self.0.message(d)
    }

    fn fix(&self, d: &dyn Diagnostic) -> Option<String> {
        self.0.fix(d)
    }
}

fn words() -> Said {
    Said(
        Catalog::en_us(&[
            command_rules::EN_US,
            posix_frontend::EN_US,
            crate::EN_US,
            claude_hook::EN_US,
            confirm_store::EN_US,
        ])
        .expect("the catalog"),
    )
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

/// Reads `tool|command|file` lines: a tiny wire of the tests' own, whose
/// deny is `DENY:<reason>`, so a reason is read plainly.
struct Wire;

impl HookEngine for Wire {
    fn name(&self) -> &str {
        "wire"
    }

    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        let text = String::from_utf8_lossy(input);
        if text == "undecodable" || !text.contains('|') {
            return Err(Box::new(claude_hook::Undecodable {
                detail: "unexpected end of JSON input".to_string(),
            }));
        }
        let mut fields = text.splitn(3, '|');
        let tool = fields.next().unwrap_or_default().to_string();
        Ok(Request {
            ungated: tool == "Strange",
            shell: (tool == "PowerShell").then_some(Shell::Pwsh),
            tool_name: tool,
            command: fields.next().unwrap_or_default().to_string(),
            file_path: fields.next().unwrap_or_default().to_string(),
        })
    }

    fn deny(&self, reason: &str) -> Denied {
        Denied {
            stdout: format!("DENY:{reason}").into_bytes(),
            ..Denied::default()
        }
    }
}

/// Another engine, to be detected from a payload.
struct Other;

impl HookEngine for Other {
    fn name(&self) -> &str {
        "other"
    }

    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>> {
        let text = String::from_utf8_lossy(input);
        match text.strip_prefix("other:") {
            Some(command) => Ok(Request {
                tool_name: "Run".to_string(),
                command: command.to_string(),
                ..Request::default()
            }),
            None => Err(Box::new(claude_hook::Undecodable {
                detail: "not mine".to_string(),
            })),
        }
    }

    fn deny(&self, reason: &str) -> Denied {
        Denied {
            stdout: format!("OTHER-DENY:{reason}").into_bytes(),
            ..Denied::default()
        }
    }
}

struct Rules {
    path: Option<String>,
    config: Result<Config, String>,
}

impl RulesSource for Rules {
    fn load(&self, _explicit: Option<&str>, _upgrade: bool) -> Result<Loaded, Unloaded> {
        match &self.config {
            Ok(config) => Ok(Loaded {
                path: self.path.clone(),
                config: config.clone(),
                generation: None,
                upgraded: None,
                note: None,
            }),
            Err(why) => Err(Unloaded::Failed(Box::new(claude_hook::Undecodable {
                detail: why.clone(),
            }))),
        }
    }
}

struct Modules(Result<Vec<String>, String>);

impl Submodules for Modules {
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>> {
        self.0
            .clone()
            .map_err(|detail| Box::new(claude_hook::Undecodable { detail }) as Box<dyn Diagnostic>)
    }
}

/// The clock the test moves.
struct Now(Cell<i64>);

impl Clock for Now {
    fn now_seconds(&self) -> u64 {
        u64::try_from(self.0.get()).unwrap_or_default()
    }
}

/// An in-memory store with Go's semantics, remembering what it was asked.
#[derive(Default)]
struct Memory {
    bands: Mutex<BTreeMap<String, Band>>,
    writes: Mutex<u32>,
    trouble: Mutex<Option<String>>,
}

impl ConfirmStore for &Memory {
    fn transact(
        &self,
        key: &str,
        now: i64,
        step: &mut dyn FnMut(Option<Band>) -> Change,
    ) -> Vec<Box<dyn Diagnostic>> {
        let mut bands = self.bands.lock().expect("bands");
        match step(bands.get(key).copied()) {
            Change::Keep => {}
            Change::Set(band) => {
                bands.insert(key.to_string(), band);
                bands.retain(|_, b| b.live(now));
                *self.writes.lock().expect("writes") += 1;
            }
            Change::Clear => {
                bands.remove(key);
                bands.retain(|_, b| b.live(now));
                *self.writes.lock().expect("writes") += 1;
            }
        }
        self.trouble
            .lock()
            .expect("trouble")
            .iter()
            .map(|detail| {
                Box::new(confirm_store::Trouble::Unwritable {
                    path: "/p/.ltk/state.json".to_string(),
                    detail: detail.clone(),
                }) as Box<dyn Diagnostic>
            })
            .collect()
    }
}

struct Stores<'a>(&'a Memory, Mutex<Vec<String>>);

impl ConfirmStores for Stores<'_> {
    fn at(&self, state_path: &str) -> Box<dyn ConfirmStore + '_> {
        self.1.lock().expect("paths").push(state_path.to_string());
        Box::new(self.0)
    }
}

const CONFIG: &str = "rules:
  - id: no-force-push
    message: no force pushes
    suggest: use --force-with-lease
    match: {command: [git, push], args_all: ['--force']}
  - id: careful-rm
    message: careful with rm
    mode: confirm
    window_seconds: 30
    match: {command: [rm], args_any: ['-rf']}
  - id: slow-dd
    message: dd is slow
    mode: confirm
    window_seconds: 30
    delay_seconds: 20
    match: {command: [dd]}
  - id: no-sudo
    message: no sudo
    match: {command: [sudo]}
path_rules:
  - id: no-vendor
    message: no vendor edits
    match: {path: ['vendor/']}
  - id: docs-frozen
    message: docs are frozen
    mode: confirm
    window_seconds: 30
    match: {path: ['docs/**']}
";

fn config(yaml: &str) -> Config {
    rules_config::inspect(yaml).config.expect("a valid config")
}

/// A whole hook run's fixture.
struct Run {
    rules: Rules,
    submodules: Modules,
    store: Memory,
    now: Now,
}

impl Run {
    fn new() -> Run {
        Run {
            rules: Rules {
                path: Some("/p/.ltk/config.yaml".to_string()),
                config: Ok(config(CONFIG)),
            },
            submodules: Modules(Ok(Vec::new())),
            store: Memory::default(),
            now: Now(Cell::new(1_000_000)),
        }
    }

    fn evaluate(&self, request: HookRequest<'_>) -> (HookOutput, Vec<String>) {
        let words = words();
        let posix = PosixFrontend::new(EnvOwned);
        let frontends: [&dyn Frontend; 1] = [&posix];
        let stores = Stores(&self.store, Mutex::default());
        let engines: [&dyn HookEngine; 2] = [&Wire, &Other];
        let output = Hook {
            engines: &engines,
            rules: &self.rules,
            submodules: &self.submodules,
            frontends: &frontends,
            wrappers: &NoWrappers,
            environment: &Env,
            words: &words,
            stores: &stores,
            clock: &self.now,
            denials: None,
            program: "ltk",
        }
        .evaluate(request);
        let paths = stores.1.lock().expect("paths").clone();
        (output, paths)
    }

    fn say(&self, payload: &str) -> HookOutput {
        self.evaluate(request(payload)).0
    }
}

struct EnvOwned;

impl Environment for EnvOwned {
    fn var(&self, _name: &str) -> Option<String> {
        None
    }

    fn home_of(&self, _user: &str) -> Option<String> {
        None
    }
}

fn request(payload: &str) -> HookRequest<'_> {
    HookRequest {
        engine: "wire",
        config: None,
        shell: None,
        upgrade: false,
        payload: Ok(payload.as_bytes().to_vec()),
    }
}

fn denied(output: &HookOutput) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    stdout
        .strip_prefix("DENY:")
        .unwrap_or_else(|| panic!("not a deny: {stdout:?}"))
        .to_string()
}

fn stderr(output: &HookOutput) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

// ---- the decisions ------------------------------------------------------

#[test]
fn test_a_deny_carries_the_reason_and_the_suggestion_and_an_allow_nothing() {
    let run = Run::new();
    let out = run.say("Bash|git push --force origin main|");
    assert_eq!(
        denied(&out),
        "no force pushes\n\nUse instead: use --force-with-lease"
    );
    assert_eq!(stderr(&out), "");
    let allowed = run.say("Bash|git status|");
    assert_eq!(allowed, HookOutput::default(), "an allow writes nothing");
}

#[test]
fn test_a_file_edit_is_decided_against_the_path_rules_and_wins_over_a_command() {
    let run = Run::new();
    assert_eq!(denied(&run.say("Edit||vendor/x.go")), "no vendor edits");
    assert_eq!(run.say("Edit||src/x.go"), HookOutput::default());
    // A file path wins over a command, as in Go's Decide.
    assert_eq!(
        denied(&run.say("Edit|git push --force|vendor/x.go")),
        "no vendor edits"
    );
    assert_eq!(
        run.say("Edit|git push --force|src/x.go"),
        HookOutput::default()
    );
}

#[test]
fn test_a_deny_with_no_words_says_so() {
    let mut run = Run::new();
    run.rules.config = Ok(config(
        "rules:\n  - id: mute\n    action: deny\n    match: {command: [mute]}\n    suggest: x\n",
    ));
    assert_eq!(denied(&run.say("Bash|mute|")), "Use instead: x");
    assert_eq!(
        super::message("", ""),
        "denied by ltk (no reason or suggested alternative was configured for this rule)"
    );
}

#[test]
fn test_the_powershell_tool_names_the_dialect_and_the_flag_wins_over_it() {
    let run = Run::new();
    // No pwsh frontend here: the dialect the tool names is unparseable, an
    // allow said unanalyzed (the policy's default).
    let out = run.say("PowerShell|git push --force|");
    assert_eq!(out.stdout, b"");
    assert!(
        stderr(&out).contains("could not fully analyze this command"),
        "{}",
        stderr(&out)
    );
    // --shell wins over the tool's hint: parsed as bash, denied.
    let forced = HookRequest {
        shell: Some("bash"),
        ..request("PowerShell|git push --force|")
    };
    assert_eq!(
        denied(&run.evaluate(forced).0),
        "no force pushes\n\nUse instead: use --force-with-lease"
    );
}

// ---- notes on stderr ----------------------------------------------------

#[test]
fn test_an_allow_that_was_not_analyzed_says_so_on_stderr() {
    let run = Run::new();
    let out = run.say("Bash|echo 'unterminated|");
    assert_eq!(out.stdout, b"");
    let note = stderr(&out);
    assert!(
        note.starts_with("ltk: could not fully analyze this command ("),
        "{note}"
    );
    assert!(
        note.ends_with("); allowed per defaults.on_parse_error (default: allow)\n"),
        "{note}"
    );
}

// A project that never configured ltk is not gated, by design; by design is
// not invisible.
#[test]
fn test_no_config_says_nothing_is_being_gated() {
    let mut run = Run::new();
    run.rules = Rules {
        path: None,
        config: Ok(config("")),
    };
    let out = run.say("Bash|git status|");
    assert_eq!(out.stdout, b"");
    assert_eq!(
        stderr(&out),
        "ltk: no rules config found (searched cwd and ancestors for .ltk/config.yaml, .ltk.yaml, llm-tool-killer.yaml, .llm-tool-killer.yaml, .config/llm-tool-killer.yaml); nothing is being gated\n"
    );
    // Another note already said suppresses it.
    let out = run.say("Bash|echo 'unterminated|");
    assert!(
        stderr(&out).contains("could not fully analyze"),
        "{}",
        stderr(&out)
    );
    assert!(!stderr(&out).contains("nothing is being gated"));
    // The decision is untouched: a deny there is a deny with no note.
    let mut run = Run::new();
    run.rules = Rules {
        path: None,
        config: Ok(config(CONFIG)),
    };
    let out = run.say("Bash|sudo ls|");
    assert_eq!(denied(&out), "no sudo");
    assert!(stderr(&out).contains("nothing is being gated"));
}

// ---- every fail-closed path is a deny -----------------------------------------

#[test]
fn test_an_unknown_engine_denies_in_the_default_wire() {
    let run = Run::new();
    let (out, _) = run.evaluate(HookRequest {
        engine: "opencode",
        ..request("Bash|git status|")
    });
    assert_eq!(
        denied(&out),
        "ltk is misconfigured: unknown --engine \"opencode\"; denying everything it guards until the hook command is fixed"
    );
}

// An unknown --engine denies in the wire of the host the payload came from,
// else the default's: a deny a host cannot read is no deny.
#[test]
fn test_an_unknown_engine_is_denied_in_the_wire_the_payload_is_in() {
    let run = Run::new();
    let (out, _) = run.evaluate(HookRequest {
        engine: "nope",
        ..request("other:ls")
    });
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        text.starts_with("OTHER-DENY:ltk is misconfigured: unknown --engine \"nope\""),
        "{text}"
    );
    // Nothing detected (unreadable, empty, undecodable): the default.
    for payload in [
        Err("broken pipe".to_string()),
        Ok(Vec::new()),
        Ok(b"???".to_vec()),
    ] {
        let (out, _) = run.evaluate(HookRequest {
            engine: "nope",
            payload,
            ..request("")
        });
        assert!(
            String::from_utf8_lossy(&out.stdout).starts_with("DENY:ltk is misconfigured"),
            "{out:?}"
        );
    }
}

#[test]
fn test_an_unknown_shell_denies() {
    let run = Run::new();
    for shell in ["fish", "BASH", " bash"] {
        let (out, _) = run.evaluate(HookRequest {
            shell: Some(shell),
            ..request("Bash|git status|")
        });
        assert_eq!(
            denied(&out),
            format!(
                "ltk is misconfigured: unknown --shell {} (known: sh, bash, zsh, mksh, pwsh, cmd); denying everything it guards until the hook command is fixed",
                go_text::quote(shell)
            )
        );
    }
    // The empty flag is no flag; a known one decides normally.
    for shell in ["", "bash", "zsh", "sh", "mksh", "pwsh", "cmd"] {
        let (out, _) = run.evaluate(HookRequest {
            shell: Some(shell),
            ..request("Bash|git status|")
        });
        assert!(
            out.stdout.is_empty() || shell == "pwsh" || shell == "cmd",
            "{shell}: {out:?}"
        );
    }
}

#[test]
fn test_a_config_that_does_not_load_denies_with_why() {
    let mut run = Run::new();
    run.rules.config = Err("rule \"x\": id: duplicate rule id".to_string());
    assert_eq!(
        denied(&run.say("Bash|git status|")),
        "ltk could not load its rules config and is denying everything it guards until the config is fixed: rule \"x\": id: duplicate rule id"
    );
}

#[test]
fn test_submodules_that_cannot_be_resolved_deny() {
    let mut run = Run::new();
    run.submodules = Modules(Err("read .gitmodules: permission denied".to_string()));
    assert_eq!(
        denied(&run.say("Bash|git status|")),
        "ltk could not resolve the @submodules rule sentinel and is denying everything it guards until it is fixed: read .gitmodules: permission denied"
    );
}

#[test]
fn test_a_payload_that_cannot_be_read_or_decoded_denies() {
    let run = Run::new();
    let (out, _) = run.evaluate(HookRequest {
        payload: Err("broken pipe".to_string()),
        ..request("")
    });
    assert_eq!(
        denied(&out),
        "ltk could not read the hook payload and is denying this action: broken pipe"
    );
    assert_eq!(
        denied(&run.say("undecodable")),
        "ltk could not parse the hook payload and is denying this action: unexpected end of JSON input"
    );
}

// The order is Go's: a broken config is met before a bad payload.
#[test]
fn test_the_failures_are_met_in_gos_order() {
    let mut run = Run::new();
    run.rules.config = Err("broken".to_string());
    let (out, _) = run.evaluate(HookRequest {
        shell: Some("fish"),
        payload: Err("closed".to_string()),
        ..request("")
    });
    assert!(
        denied(&out).contains("unknown --shell"),
        "the shell comes first"
    );
    let (out, _) = run.evaluate(HookRequest {
        payload: Err("closed".to_string()),
        ..request("")
    });
    assert!(
        denied(&out).contains("could not load its rules config"),
        "then the config"
    );
}

// The installed matcher fired on a tool the adapter does not read: the
// narrow exception to fail open, with the fix line the model is told.
#[test]
fn test_an_ungated_tool_is_denied_with_its_fix_line() {
    let run = Run::new();
    let reason = denied(&run.say("Strange|git status|"));
    assert!(
        reason.starts_with("ltk could not read wire tool \"Strange\"'s payload \u{2014} it matched the installed hook but is not in ltk's gated tool set, so no rule could be evaluated against it \u{2014} and is denying this call rather than letting it through unchecked."),
        "{reason}"
    );
    assert!(
        reason.ends_with(
            "\nfix: add \"Strange\" to the engine's gated tools and re-run 'ltk manage install'"
        ),
        "{reason}"
    );
    assert!(
        !reason.contains("To fix"),
        "the remedy is the fix line alone"
    );
}

// ---- confirm by repeat --------------------------------------------------------

const ARM_TAIL: &str =
    " If that is truly the case, run the exact same command again within 30s to proceed.";

#[test]
fn test_the_first_denial_arms_and_explains_a_repeat_is_allowed_once() {
    let run = Run::new();
    let first = run.say("Bash|rm -rf build|");
    let reason = denied(&first);
    assert!(
        reason.starts_with("careful with rm\n\nSTOP and re-evaluate."),
        "{reason}"
    );
    assert!(reason.ends_with(ARM_TAIL), "{reason}");
    assert_eq!(stderr(&first), "");
    run.now.0.set(1_000_001);
    let second = run.say("Bash|rm -rf build|");
    assert_eq!(second.stdout, b"", "a repeat in the band is allowed");
    assert_eq!(
        stderr(&second),
        "ltk: command repeated within the override window \u{2014} allowing.\n"
    );
    // Single use: the next attempt arms again.
    let third = run.say("Bash|rm -rf build|");
    assert!(denied(&third).ends_with(ARM_TAIL));
}

#[test]
fn test_a_repeat_inside_the_delay_is_rebuked_and_does_not_reset_the_timer() {
    let run = Run::new();
    let first = denied(&run.say("Bash|dd if=a of=b|"));
    assert!(
        first.ends_with(" If that is truly the case, wait at least 20s, then run the exact same command again (within 30s) to proceed."),
        "{first}"
    );
    assert_eq!(*run.store.writes.lock().expect("writes"), 1);
    run.now.0.set(1_000_002);
    let early = denied(&run.say("Bash|dd if=a of=b|"));
    assert!(
        early.starts_with("dd is slow\n\nYou repeated this almost immediately"),
        "{early}"
    );
    assert!(early.contains("wait 18s more"), "{early}");
    assert_eq!(
        *run.store.writes.lock().expect("writes"),
        1,
        "a repeat inside the delay writes nothing"
    );
    // The timer was not reset by the early repeat: the band opens 20 s
    // after the ARM.
    run.now.0.set(1_000_019);
    assert!(denied(&run.say("Bash|dd if=a of=b|")).contains("wait 1s more"));
    run.now.0.set(1_000_020);
    let honoured = run.say("Bash|dd if=a of=b|");
    assert_eq!(honoured.stdout, b"");
    assert!(stderr(&honoured).starts_with("ltk: command repeated"));
}

#[test]
fn test_an_expired_window_arms_afresh() {
    let run = Run::new();
    denied(&run.say("Bash|rm -rf build|"));
    run.now.0.set(1_000_030); // the window (30 s) has closed
    let again = denied(&run.say("Bash|rm -rf build|"));
    assert!(again.ends_with(ARM_TAIL), "{again}");
    assert_eq!(*run.store.writes.lock().expect("writes"), 2);
}

// An inviolate rule never arms: repeating it never helps, and the store is
// not so much as opened.
#[test]
fn test_an_inviolate_rule_never_arms() {
    let run = Run::new();
    for _ in 0..2 {
        let (out, paths) = run.evaluate(request("Bash|sudo ls|"));
        assert_eq!(denied(&out), "no sudo");
        assert_eq!(paths, Vec::<String>::new(), "the store is never opened");
    }
    let (out, paths) = run.evaluate(request("Edit||vendor/x.go"));
    assert_eq!(denied(&out), "no vendor edits");
    assert_eq!(paths, Vec::<String>::new());
    assert!(run.store.bands.lock().expect("bands").is_empty());
}

// A file edit is held under `edit:<path>`; a command under the trimmed
// command; neither consumes the other's.
#[test]
fn test_the_key_is_edit_colon_the_path_or_the_trimmed_command() {
    let run = Run::new();
    denied(&run.say("Edit||docs/a.md"));
    denied(&run.say("Bash|  rm -rf build \n|"));
    let keys: Vec<String> = run
        .store
        .bands
        .lock()
        .expect("bands")
        .keys()
        .cloned()
        .collect();
    assert_eq!(keys, ["edit:docs/a.md", "rm -rf build"]);
    // The edit repeats, and another path does not consume it.
    assert!(denied(&run.say("Edit||docs/b.md")).ends_with(ARM_TAIL));
    assert_eq!(run.say("Edit||docs/a.md").stdout, b"");
    // The command repeats however it is padded.
    assert_eq!(run.say("Bash|rm -rf build|").stdout, b"");
    // A different command does not consume another's override.
    denied(&run.say("Bash|rm -rf one|"));
    assert!(denied(&run.say("Bash|rm -rf two|")).ends_with(ARM_TAIL));
}

// A store that fails never changes the decision: the denial stands (or the
// repeat is honoured) and the trouble is said, after the notes.
#[test]
fn test_a_store_that_fails_changes_no_decision_but_is_said() {
    let run = Run::new();
    *run.store.trouble.lock().expect("trouble") = Some("read-only file system".to_string());
    let out = run.say("Bash|rm -rf build|");
    assert!(denied(&out).ends_with(ARM_TAIL));
    assert_eq!(
        stderr(&out),
        "ltk: could not read or persist confirm-by-repeat state (write /p/.ltk/state.json: read-only file system) \u{2014} the override may not take effect\n"
    );
    run.now.0.set(1_000_001);
    let repeat = run.say("Bash|rm -rf build|");
    assert_eq!(repeat.stdout, b"", "the repeat is honoured all the same");
    let said = stderr(&repeat);
    assert!(
        said.starts_with("ltk: command repeated within the override window"),
        "{said}"
    );
    assert!(said.contains("could not read or persist"), "{said}");
}

// The state lives in a `.ltk` directory anchored to the resolved config,
// never the working directory.
#[test]
fn test_the_state_is_kept_beside_the_resolved_config() {
    let run = Run::new();
    let (_, paths) = run.evaluate(request("Bash|rm -rf build|"));
    assert_eq!(paths, ["/p/.ltk/state.json"]);
    for (config, want) in [
        (Some(".ltk/config.yaml"), ".ltk/state.json"),
        (
            Some("/home/u/proj/.ltk/config.yaml"),
            "/home/u/proj/.ltk/state.json",
        ),
        (Some(".ltk.yaml"), ".ltk/state.json"),
        (
            Some("/home/u/proj/.ltk.yaml"),
            "/home/u/proj/.ltk/state.json",
        ),
        (Some("llm-tool-killer.yaml"), ".ltk/state.json"),
        (
            Some(".config/llm-tool-killer.yaml"),
            ".config/.ltk/state.json",
        ),
        (Some("../.ltk/config.yaml"), "../.ltk/state.json"),
        (None, ".ltk/state.json"),
    ] {
        assert_eq!(state_path(config), want, "{config:?}");
    }
}
