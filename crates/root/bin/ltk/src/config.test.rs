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
fn test_validate_of_the_extensions_shapes_is_its_golden_and_exits_48() {
    let temp = project("extension-shapes.yaml");
    let ran = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!(ran.code, 48);
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!(
            "../fixtures/config/extension-shapes.validate.json"
        ))
    );
}

#[test]
fn test_validate_of_a_string_match_path_is_a_decode_problem_at_its_value() {
    let temp = project("string-path.yaml");
    let ran = run_in(temp.path(), &["config", "validate", "--format", "json"]);
    assert_eq!(ran.code, 48);
    assert_eq!(
        answer(&ran, &temp),
        golden(include_str!("../fixtures/config/string-path.validate.json"))
    );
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
        for name in [
            "valid.yaml",
            "extension-shapes.yaml",
            "string-path.yaml",
            "many-problems.yaml",
        ] {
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
        guard_application::diagnostic_samples(),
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
