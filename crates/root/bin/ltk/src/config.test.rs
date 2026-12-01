//! Acceptance: `ltk config show` and `ltk config validate` as separate
//! processes, in a temporary directory holding a fixture config, their
//! JSON held to the committed goldens and, as the tests of guard-application
//! hold the types, to the schemas.

use std::path::Path;

use file_system::{Fs, Perms};
use serde_json::Value;

use super::{run_in, Ran, Temp};

/// A temporary directory holding `fixtures/config/<name>` as `.ltk.yaml`.
fn project(name: &str) -> Temp {
    let temp = Temp::new();
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR"))).expect("fs");
    let text = fs
        .read_to_string(Path::new(&format!("fixtures/config/{name}")))
        .expect("the fixture");
    fs.write_atomic(
        &temp.path().join(".ltk.yaml"),
        text.as_bytes(),
        Perms::Exact(os::Mode::FILE),
    )
    .expect("the config");
    temp
}

/// The answer on stdout with the temporary directory's name taken out, so a
/// golden holds no machine's path.
fn answer(ran: &Ran, temp: &Temp) -> Value {
    let text = ran
        .stdout
        .replace(&temp.path().display().to_string(), "<dir>");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("json: {e}: {text}"))
}

fn golden(text: &str) -> Value {
    serde_json::from_str(text).expect("a committed golden")
}

#[test]
fn test_show_of_the_valid_fixture_is_its_golden() {
    let temp = project("valid.yaml");
    let ran = run_in(temp.path(), &["config", "show", "--format", "json"]);
    assert_eq!((ran.code, ran.stderr.as_str()), (0, ""));
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!("../fixtures/config/valid.show.json"))
    );
}

#[test]
fn test_validate_of_the_valid_fixture_is_valid_and_exits_0() {
    let temp = project("valid.yaml");
    let ran = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!(ran.code, 0);
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!("../fixtures/config/valid.validate.json"))
    );
}

#[test]
fn test_validate_reports_the_extensions_three_shapes_as_migrated_not_as_problems() {
    let temp = project("extension-shapes.yaml");
    let ran = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!((ran.code, ran.stderr.as_str()), (0, ""));
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!(
            "../fixtures/config/extension-shapes.validate.json"
        ))
    );
}

#[test]
fn test_show_gives_the_old_shapes_as_their_generation_2_form() {
    let temp = project("extension-shapes.yaml");
    let ran = run_in(temp.path(), &["config", "show", "--format", "json"]);
    assert_eq!(ran.code, 0);
    let shown = answer(&ran, &temp);
    assert_eq!(
        shown["generation"],
        serde_json::json!({"found": 0, "current": 2, "migrated": true})
    );
    assert_eq!(
        shown["rules"][0]["match"]["command"],
        serde_json::json!(["git", "push"])
    );
    assert_eq!(
        shown["path_rules"][0]["match"]["path"],
        serde_json::json!(["*.rs"])
    );
    assert_eq!(shown["schema_version"], Value::Null);
}

#[test]
fn test_check_evaluates_the_old_shapes_as_their_generation_2_form() {
    let temp = project("extension-shapes.yaml");
    let check = |args: &[&str]| {
        let mut full = vec!["check", "--format", "json"];
        full.extend_from_slice(args);
        let ran = run_in(temp.path(), &full);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        serde_json::from_str::<Value>(&ran.stdout).expect("json")
    };
    let denied = check(&["--command", "git push origin main"]);
    assert_eq!(
        (&denied["decision"], &denied["rule_id"]),
        (&Value::from("deny"), &Value::from("scalar-command"))
    );
    assert_eq!(denied["generation"]["found"], 0);
    assert_eq!(check(&["--command", "git status"])["decision"], "allow");
    let path = check(&["--path", "src/lib.rs"]);
    assert_eq!(
        (&path["decision"], &path["rule_id"]),
        (&Value::from("deny"), &Value::from("string-path"))
    );
    assert_eq!(check(&["--path", "README.md"])["decision"], "allow");
}

/// The file `.ltk.yaml` of `temp` and its backup beside it.
fn config_text(temp: &Temp) -> String {
    read(&temp.path().join(".ltk.yaml")).expect("the config")
}

/// A file of the real filesystem, through the seam.
fn read(path: &Path) -> std::io::Result<String> {
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR")))?;
    fs.read_to_string(path)
}

#[test]
fn test_no_verb_writes_the_config_without_write_upgrades() {
    let temp = project("extension-shapes.yaml");
    let before = config_text(&temp);
    for args in [
        &["config", "validate"][..],
        &["config", "show"],
        &["check", "--command", "ls"],
    ] {
        let mut full = args.to_vec();
        full.extend(["--format", "json"]);
        assert_eq!(run_in(temp.path(), &full).code, 0, "{args:?}");
    }
    assert_eq!(config_text(&temp), before);
    assert!(read(&temp.path().join(".ltk.yaml.pre-0")).is_err());
}

#[test]
fn test_write_upgrades_replaces_the_file_with_its_current_generation_keeping_a_backup() {
    for verb in [
        &["config", "validate"][..],
        &["config", "show"],
        &["check", "--command", "ls"],
    ] {
        let temp = project("extension-shapes.yaml");
        let before = config_text(&temp);
        let mut args = verb.to_vec();
        args.extend(["--format", "json", "--write-upgrades"]);
        let ran = run_in(temp.path(), &args);
        assert_eq!((ran.code, ran.stderr.as_str()), (0, ""), "{verb:?}");
        let said = answer(&ran, &temp);
        assert_eq!(said["upgraded"]["from"], 0, "{verb:?}");
        assert_eq!(said["upgraded"]["to"], 2);
        let backup = temp.path().join(".ltk.yaml.pre-0");
        assert_eq!(read(&backup).expect("the backup"), before);
        let after = config_text(&temp);
        assert!(after.contains("schema_version: 2"), "{after}");
        assert!(!after.contains("version: 1\n"), "{after}");
        // Written once: the next run finds it current and writes nothing.
        let again = run_in(temp.path(), &args);
        assert_eq!(again.code, 0);
        let again = answer(&again, &temp);
        assert!(again.get("upgraded").is_none());
        assert_eq!(again["generation"]["migrated"], false);
        assert_eq!(config_text(&temp), after);
    }
}

#[test]
fn test_write_upgrades_writes_nothing_of_a_config_that_holds_problems() {
    let temp = project("many-problems.yaml");
    let before = config_text(&temp);
    // Generation 1, with problems: nothing is replaced.
    let ran = run_in(
        temp.path(),
        &["config", "validate", "--format", "json", "--write-upgrades"],
    );
    assert_eq!(ran.code, 48);
    assert_eq!(config_text(&temp), before);
}

#[test]
fn test_validate_of_a_config_with_many_problems_lists_them_all() {
    let temp = project("many-problems.yaml");
    let ran = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!(ran.code, 48);
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!(
            "../fixtures/config/many-problems.validate.json"
        ))
    );
}

#[test]
fn test_show_of_an_invalid_config_is_refused_with_the_envelope() {
    let temp = project("many-problems.yaml");
    let ran = run_in(temp.path(), &["config", "show", "--format", "json"]);
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: Value = serde_json::from_str(&ran.stderr).expect("json");
    assert_eq!(envelope["code"], "guard-application-config-invalid");
    assert!(envelope["fix"].is_string());
}

#[test]
fn test_with_no_config_show_says_so_and_validate_is_valid() {
    let temp = Temp::new();
    let show = run_in(temp.path(), &["config", "show", "--format", "json"]);
    assert_eq!(show.code, 0);
    assert_eq!(
        serde_json::from_str::<Value>(&show.stdout).expect("json"),
        golden(include_str!("../fixtures/config/none.show.json"))
    );
    let validate = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!(validate.code, 0);
    assert_eq!(
        serde_json::from_str::<Value>(&validate.stdout).expect("json"),
        golden(include_str!("../fixtures/config/none.validate.json"))
    );
}

#[test]
fn test_the_answers_conform_to_the_committed_schemas() {
    for (verb, schema) in [
        ("show", guard_application::schema::CONFIG_SHOW),
        ("validate", guard_application::schema::CONFIG_VALIDATE),
    ] {
        let schema: Value = serde_json::from_str(schema).expect("a schema");
        for name in ["valid.yaml", "extension-shapes.yaml", "many-problems.yaml"] {
            if verb == "show" && name != "valid.yaml" {
                continue;
            }
            let temp = project(name);
            let ran = run_in(temp.path(), &["config", verb, "--format", "json"]);
            let answer: Value = serde_json::from_str(&ran.stdout).expect("json");
            assert_eq!(
                guard_application::schema::conforms(&schema, &answer),
                Ok(()),
                "{verb} {name}"
            );
        }
    }
}

/// docs/codes.md lists every code `config validate` can answer with, and
/// the one `config show` declines with.
#[test]
fn test_every_code_a_problem_can_have_is_listed_in_the_codes_page() {
    let page = include_str!("../../../../../docs/codes.md");
    let samples: Vec<Box<dyn coded_diagnostic::Diagnostic>> = [
        command_rules::diagnostic_samples(),
        rules_config::diagnostic_samples(),
        // `manage`'s notices are the installer's words, not problems.
        guard_application::diagnostic_samples()
            .into_iter()
            .filter(|d| {
                [
                    "config-invalid",
                    "unknown-shell",
                    "unknown-host-shell",
                    "internal-error",
                    "unsupported-shell",
                ]
                .iter()
                .any(|name| d.code() == format!("guard-application-{name}"))
            })
            .collect(),
    ]
    .into_iter()
    .flatten()
    .collect();
    // A problem's code is its diagnostic's. Not problems: where a rule is
    // (`at-`), the @submodules expansion, the config found or not, the
    // file that could not be read, the loader's wrappers.
    let not_problems = [
        "command-rules-at-",
        "command-rules-expand-submodules",
        "rules-config-no-config",
        "rules-config-unreadable",
        "rules-config-refused",
        "rules-config-load-failed",
    ];
    let mut missing = Vec::new();
    for sample in &samples {
        let code = sample.code();
        if not_problems.iter().any(|p| code.starts_with(p)) {
            continue;
        }
        if !page.contains(&format!("`{code}`")) {
            missing.push(code.to_string());
        }
    }
    missing.sort();
    missing.dedup();
    assert_eq!(missing, Vec::<String>::new());
}

// ---- The VS Code client's findings: --config FILE, unknown verbs, edits. ----

/// A directory with no config of its own and the fixture `name` beside it,
/// not under a name the search finds.
fn project_with_file(name: &str) -> (Temp, String) {
    let temp = Temp::new();
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR"))).expect("fs");
    let text = fs
        .read_to_string(Path::new(&format!("fixtures/config/{name}")))
        .expect("the fixture");
    let path = temp.path().join("unsaved-copy.yaml");
    fs.write_atomic(&path, text.as_bytes(), Perms::Exact(os::Mode::FILE))
        .expect("the copy");
    (temp, path.display().to_string())
}

#[test]
fn test_config_flag_reads_the_named_file_where_no_config_is_found() {
    let (temp, file) = project_with_file("many-problems.yaml");
    let validate = run_in(
        temp.path(),
        &["config", "validate", "--config", &file, "--format", "json"],
    );
    assert_eq!(validate.code, 48);
    let said: Value = serde_json::from_str(&validate.stdout).expect("json");
    assert_eq!(said["config_path"], file.as_str());
    assert_eq!(said["problems"].as_array().expect("a list").len(), 7);
    let (temp, file) = project_with_file("valid.yaml");
    let show = run_in(
        temp.path(),
        &["config", "show", "--config", &file, "--format", "json"],
    );
    assert_eq!(show.code, 0, "{}", show.stderr);
    let shown: Value = serde_json::from_str(&show.stdout).expect("json");
    assert_eq!(
        (&shown["config_path"], &shown["gating"]),
        (&Value::from(file.as_str()), &Value::Bool(true))
    );
    assert_eq!(shown["rules"].as_array().expect("rules").len(), 3);
}

#[test]
fn test_config_flag_wins_over_the_config_the_search_finds() {
    let temp = project("valid.yaml");
    let (_kept, other) = project_with_file("extension-shapes.yaml");
    let shown = run_in(
        temp.path(),
        &["config", "show", "--config", &other, "--format", "json"],
    );
    let shown: Value = serde_json::from_str(&shown.stdout).expect("json");
    assert_eq!(shown["rules"][0]["id"], "scalar-command");
}

#[test]
fn test_config_flag_on_schema_prints_the_schema_of_the_files_generation() {
    let (temp, file) = project_with_file("extension-shapes.yaml");
    let title = |args: &[&str]| {
        let ran = run_in(temp.path(), args);
        assert_eq!(ran.code, 0, "{}", ran.stderr);
        let schema: Value = serde_json::from_str(&ran.stdout).expect("a schema");
        schema["title"].as_str().expect("a title").to_string()
    };
    assert_eq!(
        title(&["config", "schema", "--config", &file]),
        "ltk config, generation 0"
    );
    // An explicit generation wins.
    assert_eq!(
        title(&[
            "config",
            "schema",
            "--config",
            &file,
            "--schema-version",
            "2"
        ]),
        "ltk config, generation 2"
    );
}

#[test]
fn test_config_flag_naming_a_file_that_is_not_there_is_a_failure() {
    let temp = Temp::new();
    for verb in ["show", "validate", "schema"] {
        let ran = run_in(
            temp.path(),
            &["config", verb, "--config", "/nonexistent/x.yaml"],
        );
        assert_eq!(ran.code, 32, "{verb}");
        let envelope: Value = serde_json::from_str(&ran.stderr).expect("the envelope");
        assert_eq!(envelope["code"], "rules-config-unreadable", "{verb}");
    }
}

#[test]
fn test_an_unknown_verb_is_a_usage_error_exit_48_with_the_envelope_cli_wide() {
    let temp = Temp::new();
    for (args, program) in [
        (&["config", "bogus"][..], "ltk config"),
        (&["manage", "bogus"], "ltk manage"),
        (&["bogus"], "ltk"),
    ] {
        let ran = run_in(temp.path(), args);
        assert_eq!((ran.code, ran.stdout.as_str()), (48, ""), "{args:?}");
        let envelope: Value = serde_json::from_str(&ran.stderr).expect("the envelope");
        assert!(
            envelope["code"]
                .as_str()
                .expect("a code")
                .starts_with("guard-cli-unknown-command"),
            "{args:?}: {envelope}"
        );
        assert!(
            envelope["message"]
                .as_str()
                .expect("a message")
                .contains(program),
            "{args:?}: {envelope}"
        );
    }
}

#[test]
fn test_a_group_alone_still_answers_its_help() {
    let temp = Temp::new();
    for args in [&["config"][..], &["manage"], &["config", "--help"]] {
        let ran = run_in(temp.path(), args);
        assert_eq!(ran.code, 0, "{args:?}");
        assert!(
            ran.stdout.contains("Available Commands:") || ran.stdout.contains("Usage:"),
            "{args:?}"
        );
    }
}

#[test]
fn test_a_mechanical_fix_carries_its_edit_and_a_choice_does_not() {
    let (temp, file) = project_with_file("many-problems.yaml");
    let ran = run_in(
        temp.path(),
        &["config", "validate", "--config", &file, "--format", "json"],
    );
    let said: Value = serde_json::from_str(&ran.stdout).expect("json");
    let schema: Value =
        serde_json::from_str(guard_application::schema::CONFIG_VALIDATE).expect("a schema");
    assert_eq!(guard_application::schema::conforms(&schema, &said), Ok(()));
    let with_edit: Vec<(&str, &Value)> = said["problems"]
        .as_array()
        .expect("problems")
        .iter()
        .filter_map(|p| {
            p.get("edit")
                .map(|e| (p["code"].as_str().expect("a code"), e))
        })
        .collect();
    assert_eq!(
        with_edit,
        vec![(
            "command-rules-alignment-for-action",
            &serde_json::json!({"line": 16, "column": 14, "end_line": 16, "end_column": 20, "text": "subsequence"})
        )]
    );
}

#[test]
fn test_config_path_is_always_absolute_even_for_a_relative_config_flag() {
    let (temp, _) = project_with_file("valid.yaml");
    let canonical = temp.path().join("unsaved-copy.yaml").display().to_string();
    for args in [
        &["config", "show", "--config", "unsaved-copy.yaml"][..],
        &["config", "validate", "--config", "./unsaved-copy.yaml"],
        &["check", "--command", "ls", "--config", "unsaved-copy.yaml"],
    ] {
        let mut full = args.to_vec();
        full.extend(["--format", "json"]);
        let ran = run_in(temp.path(), &full);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        let said: Value = serde_json::from_str(&ran.stdout).expect("json");
        assert_eq!(said["config_path"], canonical.as_str(), "{args:?}");
    }
}
