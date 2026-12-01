//! Acceptance: `ltk check` as a separate process, held to what Go ltk
//! answered (fixtures/go/check.jsonl, from scripts/go-ltk-check-fixtures.sh)
//! for every command under every config and none: the decision, message,
//! suggestion and analyzed of the json, the text, and the note on stderr;
//! but for what fixtures/divergences.yaml lists under `checks`. The new
//! fields, `--path`, and the family's errors are held case by case.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{run_in, Ran, Temp};

/// One recorded case.
#[derive(serde::Deserialize, Debug)]
struct Go {
    config: Option<String>,
    id: String,
    command: String,
    shell: Option<String>,
    code: i32,
    json: String,
    text: String,
    stderr: String,
}

fn recorded() -> Vec<Go> {
    include_str!("../fixtures/go/check.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect()
}

fn config_path(name: &str) -> String {
    format!(
        "{}/fixtures/check/configs/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

/// The binary's run of the case, in the json format and the text.
fn ran(case: &Go, format: &str) -> Ran {
    let temp = Temp::new();
    let mut args = vec!["check", "--command", case.command.as_str()];
    let config = case.config.as_deref().map(config_path);
    if let Some(config) = &config {
        args.extend(["--config", config]);
    }
    if let Some(shell) = &case.shell {
        args.extend(["--shell", shell]);
    }
    args.extend(["--format", format]);
    run_in(temp.path(), &args)
}

fn key(case: &Go) -> String {
    format!("{}/{}", case.config.as_deref().unwrap_or("-"), case.id)
}

/// Where the case differs from Go, if it does.
fn difference(case: &Go) -> Option<String> {
    let json = ran(case, "json");
    let text = ran(case, "text");
    if case.code != 0 {
        // Go fails loud with exit 1; the family declines with 48.
        let envelope: Result<Value, _> = serde_json::from_str(&json.stderr);
        let ok = json.code == 48
            && envelope.is_ok_and(|e| e["code"] == "guard-application-unknown-shell");
        return (!ok).then(|| format!("a refusal: {} {}", json.code, json.stderr));
    }
    if json.code != 0 || text.code != 0 {
        return Some(format!(
            "exit {} / {}: {}",
            json.code, text.code, json.stderr
        ));
    }
    let want: Value = serde_json::from_str(&case.json).expect("Go's json");
    let got: Value = serde_json::from_str(&json.stdout).expect("our json");
    // A parse error is each parser's own words; the reason that holds it is
    // held up to them.
    let parsed = |v: &Value| -> Value {
        let mut v = v.clone();
        if v.get("parse_error").is_some() {
            if let Some(m) = v["message"].as_str().and_then(|m| m.split(" (").next()) {
                v["message"] = Value::String(m.to_string());
            }
        }
        v
    };
    let (want, got) = (parsed(&want), parsed(&got));
    for field in ["decision", "message", "suggestion", "analyzed"] {
        let (w, g) = (want.get(field), got.get(field));
        if w != g && !(field == "analyzed" && w.is_none() && g.is_none()) {
            return Some(format!("{field}: Go {w:?}, here {g:?}"));
        }
    }
    if want.get("parse_error").is_some() != got.get("parse_error").is_some() {
        return Some("parse_error present on one side only".to_string());
    }
    // A parse error is each parser's own words: the text is held up to it.
    let (want_text, got_text) = if want.get("parse_error").is_some() {
        let cut = |t: &str| t.split(" (").next().unwrap_or_default().to_string();
        (cut(&case.text), cut(&text.stdout))
    } else {
        (case.text.clone(), text.stdout.clone())
    };
    if want_text != got_text {
        return Some(format!("text: Go {want_text:?}, here {got_text:?}"));
    }
    if case.config.is_none()
        && case.stderr
            != json
                .stderr
                .replace(Temp::new().path().to_str().unwrap_or(""), "<dir>")
    {
        let go_note = guard_cli::parity::as_ours_note(case.stderr.trim_end());
        if !json.stderr.contains(&go_note) {
            return Some(format!("note: Go {go_note:?}, here {:?}", json.stderr));
        }
    }
    None
}

/// The cases fixtures/divergences.yaml lists under `checks`.
fn divergent() -> BTreeSet<String> {
    guard_cli::parity::divergences()
        .into_iter()
        .flat_map(|d| d.checks)
        .collect()
}

#[test]
fn test_check_answers_as_go_does_for_every_recorded_case_but_the_divergences() {
    let listed = divergent();
    let mut unexpected = Vec::new();
    let mut stale = Vec::new();
    let mut compared = 0;
    for case in recorded() {
        compared += 1;
        match (difference(&case), listed.contains(&key(&case))) {
            (Some(why), false) => unexpected.push(format!("{}: {why}", key(&case))),
            (None, true) => stale.push(key(&case)),
            _ => {}
        }
    }
    assert!(compared > 250, "the corpus is read: {compared}");
    assert_eq!(
        unexpected,
        Vec::<String>::new(),
        "answers that differ from Go's"
    );
    assert_eq!(
        stale,
        Vec::<String>::new(),
        "divergences that no longer differ"
    );
}

// ---- What `check` adds to Go's answer, and the family's conventions. ----

use std::process::Command;

use super::{binary, Isolated};

fn policy() -> String {
    config_path("policy.yaml")
}

/// `ltk check <args>` in a fresh directory, with `env` added to the
/// isolated environment.
fn check(args: &[&str], env: &[(&str, &str)]) -> (Ran, Temp) {
    let temp = Temp::new();
    let mut command = Command::new(binary());
    command
        .arg("check")
        .args(args)
        .current_dir(temp.path())
        .isolated(temp.path());
    for (name, value) in env {
        command.env(name, value);
    }
    (Ran::of(command.output().expect("ltk runs")), temp)
}

fn json(ran: &Ran) -> Value {
    serde_json::from_str(&ran.stdout).unwrap_or_else(|e| panic!("json: {e}: {}", ran.stdout))
}

fn conforms(answer: &Value) {
    let schema: Value = serde_json::from_str(guard_application::schema::CHECK).expect("a schema");
    assert_eq!(
        guard_application::schema::conforms(&schema, answer),
        Ok(()),
        "{answer:#}"
    );
}

#[test]
fn test_a_deny_is_an_answer_exit_0_with_the_rule_that_decided_it() {
    let (ran, _) = check(
        &[
            "--command",
            "git push",
            "--config",
            &policy(),
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!((ran.code, ran.stderr.as_str()), (0, ""));
    let answer = json(&ran);
    conforms(&answer);
    let mut answer = answer;
    answer["config_path"] = Value::Null;
    assert_eq!(
        answer,
        serde_json::json!({
            "format": 1, "decision": "deny", "message": "git is off limits here",
            "suggestion": "ask a human", "analyzed": true, "rule_id": "no-git",
            "rule_index": 1, "rule_kind": "command", "mode": "enable", "confirmable": false,
            "shell": "bash", "config_path": null,
            "generation": {"found": 1, "current": 2, "migrated": true},
            "gating": true, "warnings": []
        })
    );
}

#[test]
fn test_a_confirm_rules_denial_is_confirmable_with_its_window_and_delay() {
    let (ran, _) = check(
        &[
            "--command",
            "make deploy",
            "--config",
            &policy(),
            "--format",
            "json",
        ],
        &[],
    );
    let answer = json(&ran);
    conforms(&answer);
    assert_eq!(answer["mode"], "confirm");
    assert_eq!(answer["confirmable"], true);
    assert_eq!(
        (
            answer["window_seconds"].as_i64(),
            answer["delay_seconds"].as_i64()
        ),
        (Some(20), Some(2))
    );
}

#[test]
fn test_an_allow_names_no_rule_and_says_it_was_gated_by_a_config() {
    let (ran, _) = check(
        &["--command", "ls", "--config", &policy(), "--format", "json"],
        &[],
    );
    let answer = json(&ran);
    conforms(&answer);
    assert_eq!(answer["decision"], "allow");
    assert_eq!(answer["gating"], true);
    for absent in [
        "rule_id",
        "rule_index",
        "rule_kind",
        "mode",
        "message",
        "suggestion",
    ] {
        assert!(answer.get(absent).is_none(), "{absent}");
    }
    assert_eq!(answer["confirmable"], false);
}

#[test]
fn test_with_no_config_nothing_is_gated_and_the_note_is_on_stderr() {
    let (ran, _) = check(&["--command", "git push --force", "--format", "json"], &[]);
    assert_eq!(ran.code, 0);
    let answer = json(&ran);
    conforms(&answer);
    assert_eq!(answer["decision"], "allow");
    assert_eq!(
        (&answer["gating"], &answer["config_path"]),
        (&Value::Bool(false), &Value::Null)
    );
    assert!(
        ran.stderr
            .starts_with("ltk: no rules config found (searched cwd and ancestors for "),
        "{}",
        ran.stderr
    );
    assert!(ran.stderr.trim_end().ends_with("nothing is being gated"));
}

/// A directory holding `name` with the sample rules, and nothing else.
fn project_holding(name: &str) -> Temp {
    use file_system::{Fs, Perms};
    let temp = Temp::new();
    let fs = file_system::Os::new(os::host(), temp.path()).expect("fs");
    fs.write_atomic(
        &temp.path().join(name),
        include_str!("../fixtures/check/configs/sample.yaml").as_bytes(),
        Perms::Exact(os::Mode::FILE),
    )
    .expect("the config");
    temp
}

// The names of a config before ltk's own (`llm-tool-killer.yaml` and its
// two dotted forms) are not read (owner ruling Q11, 2026-12-01): a directory
// holding one has no config, so ltk gates nothing and says so, as it does
// for any directory with no config. The same rules under `.ltk.yaml` deny.
#[test]
fn test_a_directory_holding_only_the_retired_config_name_has_no_config() {
    let command = ["check", "--command", "git push --force", "--format", "json"];
    let retired = project_holding("llm-tool-killer.yaml");
    let ran = run_in(retired.path(), &command);
    assert_eq!(ran.code, 0, "{}", ran.stderr);
    let answer = json(&ran);
    assert_eq!(answer["decision"], "allow");
    assert_eq!(
        (&answer["gating"], &answer["config_path"]),
        (&Value::Bool(false), &Value::Null)
    );
    assert!(
        ran.stderr.trim_end().ends_with("nothing is being gated"),
        "{}",
        ran.stderr
    );
    assert!(!ran.stderr.contains("llm-tool-killer"), "{}", ran.stderr);
    let current = project_holding(".ltk.yaml");
    let ran = run_in(current.path(), &command);
    assert_eq!(json(&ran)["decision"], "deny", "{}", ran.stdout);
}

#[test]
fn test_an_unknown_host_shell_warns_in_the_answer_and_on_stderr() {
    let (ran, _) = check(
        &["--command", "ls", "--config", &policy(), "--format", "json"],
        &[("SHELL", "/usr/bin/fish")],
    );
    let answer = json(&ran);
    conforms(&answer);
    assert_eq!(answer["shell"], "bash");
    assert_eq!(
        answer["warnings"][0]["code"],
        "guard-application-unknown-host-shell"
    );
    assert!(
        ran.stderr.contains("warning: $SHELL is /usr/bin/fish"),
        "{}",
        ran.stderr
    );
}

#[test]
fn test_a_known_host_shell_decides_the_dialect() {
    let (ran, _) = check(
        &["--command", "ls", "--format", "json"],
        &[("SHELL", "/bin/zsh")],
    );
    assert_eq!(json(&ran)["shell"], "zsh");
}

#[test]
fn test_path_checks_a_file_edit_against_the_path_rules() {
    let config = config_path("paths.yaml");
    let (denied, _) = check(
        &[
            "--path",
            "vendor/x.go",
            "--config",
            &config,
            "--format",
            "json",
        ],
        &[],
    );
    assert_eq!(denied.code, 0);
    let answer = json(&denied);
    conforms(&answer);
    assert_eq!(answer["decision"], "deny");
    assert_eq!(
        (
            &answer["rule_id"],
            &answer["rule_kind"],
            &answer["rule_index"]
        ),
        (
            &Value::from("vendored"),
            &Value::from("path"),
            &Value::from(0)
        )
    );
    assert!(answer.get("shell").is_none());
    let (allowed, _) = check(
        &[
            "--path", "src/x.go", "--config", &config, "--format", "json",
        ],
        &[],
    );
    assert_eq!(json(&allowed)["decision"], "allow");
}

#[test]
fn test_command_and_path_are_exclusive_and_one_is_needed() {
    for args in [vec!["--command", "ls", "--path", "x"], vec![]] {
        let (ran, _) = check(&args, &[]);
        assert_eq!((ran.code, ran.stdout.as_str()), (48, ""), "{args:?}");
        let envelope: Value = serde_json::from_str(&ran.stderr).expect("the envelope");
        let code = envelope["code"].as_str().expect("a code");
        assert!(code.starts_with("guard-cli-check-"), "{code}");
    }
}

#[test]
fn test_failures_are_the_families_envelope_with_exit_48_or_32() {
    let (bad_shell, _) = check(&["--command", "ls", "--shell", "fish"], &[]);
    assert_eq!(bad_shell.code, 48);
    let envelope: Value = serde_json::from_str(&bad_shell.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-application-unknown-shell");
    assert!(envelope["fix"].is_string());
    let (missing, _) = check(&["--command", "ls", "--config", "/nonexistent/x.yaml"], &[]);
    assert_eq!(missing.code, 32);
    let envelope: Value = serde_json::from_str(&missing.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "rules-config-unreadable");
    let broken = config_path("../broken.yaml");
    let (refused, _) = check(&["--command", "ls", "--config", &broken], &[]);
    assert_eq!(refused.code, 48);
    let envelope: Value = serde_json::from_str(&refused.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "rules-config-refused");
}

#[test]
fn test_the_text_format_is_gos_verdict() {
    let (ran, _) = check(
        &[
            "--command",
            "git push",
            "--config",
            &policy(),
            "--format",
            "text",
        ],
        &[],
    );
    assert_eq!(
        ran.stdout,
        "deny\ngit is off limits here\nUse instead: ask a human\n"
    );
}

// docs/codes.md: `check` against a config that does not load is refused,
// exit 48, `rules-config-refused`, the first problem's code nested in it.
#[test]
fn test_check_of_a_config_that_does_not_load_is_refused_with_the_first_problems_code() {
    let broken = config_path("../broken.yaml");
    let (ran, _) = check(
        &["--command", "ls", "--config", &broken, "--format", "json"],
        &[],
    );
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "rules-config-refused");
    assert_eq!(
        envelope["args"]["error"]["args"]["problem"]["code"],
        "rules-config-too-new"
    );
    assert!(envelope.get("fix").is_none());
}
