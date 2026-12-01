//! The pwsh frontend held to Go's `pwsh_test.go`, over a fake runner that
//! answers canned parser JSON (no PowerShell is needed), and the parse
//! script held to Go's bytes.

use command_graph::{Script, Shell};
use guard_ports::Frontend;

use super::{PwshError, PwshFrontend, Runner, PARSE_SCRIPT};

/// Answers what it was given, whatever the source.
struct Canned(Result<Vec<u8>, PwshError>);

impl Runner for Canned {
    fn run(&self, _source: &str) -> Result<Vec<u8>, PwshError> {
        self.0.clone()
    }
}

fn fake(json: &str) -> PwshFrontend<Canned> {
    PwshFrontend::new(Canned(Ok(json.as_bytes().to_vec())))
}

fn programs(script: &Script) -> Vec<String> {
    script
        .commands()
        .iter()
        .map(|c| c.program().to_string())
        .collect()
}

#[test]
fn test_a_simple_command_is_lowered_to_its_words() {
    let f = fake(
        r#"{"commands":[{"argv":[{"k":"lit","v":"go"},{"k":"lit","v":"test"}]}],"hasErrors":false}"#,
    );
    let s = f.parse(Shell::Pwsh, "go test").expect("parses");
    assert_eq!(s.shell, Shell::Pwsh);
    assert_eq!(s.pipelines.len(), 1);
    let c = &s.pipelines[0].commands[0];
    assert_eq!(c.program(), "go");
    assert_eq!(c.argv, ["go", "test"]);
}

// FindAll answers every CommandAst flat, a nested one beside its parent.
#[test]
fn test_nested_commands_are_flattened() {
    let f = fake(
        r#"{"commands":[
            {"argv":[{"k":"lit","v":"Write-Host"},{"k":"dyn","v":"$(Remove-Item x)"}]},
            {"argv":[{"k":"lit","v":"Remove-Item"},{"k":"lit","v":"x"}]}
        ],"hasErrors":false}"#,
    );
    let s = f
        .parse(Shell::Pwsh, "Write-Host $(Remove-Item x)")
        .expect("parses");
    assert_eq!(programs(&s), ["Write-Host", "Remove-Item"]);
}

// Literals, parameters (written with their dash) and anything dynamic (as
// written) are all argv words.
#[test]
fn test_literal_parameter_and_dynamic_elements_are_all_words() {
    let f = fake(
        r#"{"commands":[{"argv":[
            {"k":"lit","v":"Get-ChildItem"},
            {"k":"param","v":"-Path"},
            {"k":"lit","v":"."},
            {"k":"dyn","v":"$env:HOME"}
        ]}],"hasErrors":false}"#,
    );
    let s = f.parse(Shell::Pwsh, "x").expect("parses");
    assert_eq!(
        s.pipelines[0].commands[0].argv,
        ["Get-ChildItem", "-Path", ".", "$env:HOME"]
    );
}

// Errors the parser reported are a refusal alongside the salvaged commands,
// so the on_parse_error policy applies: swallowing them would match a
// partial command list and allow unparseable PowerShell by default.
#[test]
fn test_parser_errors_surface_as_a_refusal_carrying_the_salvage() {
    let f = fake(
        r#"{"commands":[{"argv":[{"k":"lit","v":"Remove-Item"}]}],"hasErrors":true,"errors":["Missing closing '}'","second"]}"#,
    );
    let failure = f
        .parse(Shell::Pwsh, "if ($x) { Remove-Item")
        .expect_err("hasErrors is a refusal");
    assert_eq!(failure.reason.code(), "pwsh-frontend-parse-errors");
    let rendered = failure.reason.to_string();
    assert!(
        rendered.contains("Missing closing '}'; second"),
        "{rendered}"
    );
    assert_eq!(programs(&failure.salvaged), ["Remove-Item"]);
}

#[test]
fn test_parser_errors_without_detail_are_still_a_refusal() {
    let f = fake(r#"{"commands":[],"hasErrors":true}"#);
    let failure = f.parse(Shell::Pwsh, "if (").expect_err("a refusal");
    let catalog = presentation::Catalog::en_us(&[crate::EN_US]).expect("the catalog");
    assert_eq!(
        catalog.message(&*failure.reason),
        "pwsh: parse error: unspecified parse error"
    );
}

#[test]
fn test_a_runner_error_is_the_refusal_with_an_empty_script() {
    let f = PwshFrontend::new(Canned(Err(PwshError::Unavailable)));
    let failure = f.parse(Shell::Pwsh, "x").expect_err("a refusal");
    assert_eq!(failure.reason.code(), "pwsh-frontend-unavailable");
    assert_eq!(failure.salvaged.shell, Shell::Pwsh);
    assert!(failure.salvaged.pipelines.is_empty());
}

#[test]
fn test_output_that_is_not_the_parsers_json_is_a_refusal() {
    let failure = fake("not json")
        .parse(Shell::Pwsh, "x")
        .expect_err("a refusal");
    assert_eq!(failure.reason.code(), "pwsh-frontend-undecodable");
    assert!(failure.salvaged.pipelines.is_empty());
}

#[test]
fn test_the_frontend_reads_pwsh_alone() {
    assert_eq!(fake("{}").shells(), [Shell::Pwsh]);
}

// The program the interpreter is given is Go's, byte for byte
// (fixtures/go/parse-script.ps1, extracted from Go's source by
// scripts/go-ltk-fixtures.sh).
#[test]
fn test_the_parse_script_is_gos_byte_for_byte() {
    assert_eq!(
        PARSE_SCRIPT.as_bytes(),
        include_bytes!("../fixtures/go/parse-script.ps1")
    );
}

// The contract between the embedded PowerShell program and the structs that
// decode its output is a connascence of NAME across two languages: a key
// renamed on one side reads as a default, not an error, and commands vanish
// or `hasErrors` reads false. This needs no PowerShell, so it runs
// everywhere; it matches `key=`, a hashtable literal's form.
#[test]
fn test_the_parse_script_assigns_every_key_the_decoder_reads() {
    for key in ["argv", "k", "v", "commands", "hasErrors", "errors"] {
        assert!(
            PARSE_SCRIPT.contains(&format!("{key}=")),
            "the script never assigns {key:?}, which the decoder reads"
        );
    }
}
