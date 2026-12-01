//! Acceptance: the companion contract, as ctxloom reads it from the real
//! binary, and the rest of S0's surface at parity with Go ltk 0.7 (the
//! owner's ruling, 2026-11-02: "parity with golang version").
//! `version --format json` is fed to a port of the parsing ctxloom does at
//! boot (Go's cliversion.ParseInfo and Parse, and its lock reaper's
//! protocol check); `loadout` is Go's document with the reviewed
//! corrections applied; every other case answers as Go's recorded answer
//! (`fixtures/go/surface.jsonl`), Go's version string read as this
//! binary's.

use serde::Deserialize;

use super::{disk, run_in, Ran, Temp};

/// What ctxloom's boot probe and its lock reaper decode from `<bin>
/// version --format json` (cliversion.Info). A field left out decodes as
/// zero and one it does not know is ignored.
#[derive(Deserialize, Default, Debug)]
#[serde(default)]
struct Info {
    name: String,
    version: String,
    lock_protocol: i64,
}

/// The protocol a running binary must report, at least, before ctxloom
/// removes a lock file it may take.
const GO_LOCK_PROTOCOL: i64 = 2;

/// The name ctxloom knows this companion by: its bundle is seeded under
/// `ctxloom:companion@ltk`, and the probe's `name` is that name.
const COMPANION: &str = "ltk";

/// ctxloom's parse of the version output: the whole output decoded, and a
/// missing version an error, never an empty version.
fn parse(raw: &[u8]) -> Result<Info, String> {
    let info: Info = serde_json::from_slice(raw)
        .map_err(|e| format!("parse version --format json output: {e}"))?;
    if info.version.is_empty() {
        return Err("version --format json output has no version field".to_string());
    }
    Ok(info)
}

/// ctxloom's lock reaper's verdict on a running binary: none when it
/// reports at least the protocol required, else why it predates the
/// re-check.
fn predates_the_recheck(info: &Info) -> Option<String> {
    match info.lock_protocol {
        0 => Some("reports no lock_protocol, so it predates the re-check".to_string()),
        n if n < GO_LOCK_PROTOCOL => Some(format!(
            "reports lock_protocol {n}, below {GO_LOCK_PROTOCOL}"
        )),
        _ => None,
    }
}

/// `ltk args` in a fresh temporary HOME, which is its working directory too.
fn run(args: &[&str]) -> Ran {
    let home = Temp::new();
    run_in(home.path(), args)
}

use guard_cli::parity::{go_surface, go_version, surface_divergences, GoCase};

/// `text` with the recorded Go ltk's version string read as this binary's.
fn as_ours(text: &str) -> String {
    text.replace(&go_version(), env!("CARGO_PKG_VERSION"))
}

/// `ltk args` answers as Go's recorded case: the same exit code, stdout
/// and stderr, byte for byte, Go's version read as ours.
fn assert_answers_as_go(args: &[&str]) {
    let case = go_surface()
        .into_iter()
        .find(|case| case.args == args)
        .unwrap_or_else(|| panic!("no recorded Go case for {args:?}"));
    assert_answers_as(&case);
}

fn assert_answers_as(case: &GoCase) {
    let args: Vec<&str> = case.args.iter().map(String::as_str).collect();
    let ran = run(&args);
    assert_eq!(
        ran.code,
        i32::from(case.code),
        "{args:?}: exit code: {}",
        ran.stderr
    );
    assert_eq!(ran.stdout, as_ours(&case.stdout), "{args:?}: stdout");
    assert_eq!(ran.stderr, as_ours(&case.stderr), "{args:?}: stderr");
}

#[test]
fn test_the_version_probe_parses_as_go_ctxloom_parses_it() {
    let ran = run(&["version", "--format", "json"]);
    assert!(ran.ok, "the probe failed: {}", ran.stderr);
    let info = parse(ran.stdout.as_bytes()).unwrap_or_else(|e| panic!("{e}: {:?}", ran.stdout));
    assert_eq!(info.name, COMPANION);
    assert_eq!(
        info.name,
        env!("CARGO_PKG_NAME"),
        "the name is the package's"
    );
    assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(predates_the_recheck(&info), None, "{info:?}");
    assert_eq!(info.lock_protocol, GO_LOCK_PROTOCOL);
    assert_eq!(ran.stderr, "", "the probe says nothing on stderr");
}

// The harness's own check: the ported parse refuses what Go's refuses.
#[test]
fn test_the_ported_parse_refuses_what_go_refuses() {
    assert!(parse(b"not json").is_err());
    assert!(parse(br#"{"name":"ltk"}"#).is_err());
    assert!(parse(br#"{"name":"ltk","version":""}"#).is_err());
    let old = parse(br#"{"name":"ltk","version":"v1","extra":1}"#).unwrap();
    assert!(predates_the_recheck(&old).is_some());
    let older = parse(br#"{"name":"ltk","version":"v1","lock_protocol":1}"#).unwrap();
    assert!(predates_the_recheck(&older).is_some());
}

#[test]
fn test_version_in_text_prints_the_bare_version() {
    let ran = run(&["version", "--format", "text"]);
    assert!(ran.ok, "{}", ran.stderr);
    assert_eq!(ran.stdout, format!("{}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!(ran.stderr, "");
}

/// The reference loadout document, as `scripts/go-ltk-fixtures.sh` copied
/// it from the installed Go ltk, with the reviewed corrections applied.
#[path = "../../../../adapters/driving/guard-cli/fixtures/reviewed.rs"]
mod reviewed;

// Printed for `--format yaml`, and, as Go prints it, with no --format and
// with words after the command, which Go ignores.
#[test]
fn test_the_loadout_probe_prints_gos_document_reviewed() {
    for args in [
        &["loadout", "--format", "yaml"][..],
        &["loadout"],
        &["loadout", "extra", "--format", "yaml"],
    ] {
        let ran = run(args);
        assert!(ran.ok, "{args:?}: {}", ran.stderr);
        assert!(
            ran.stdout == reviewed::loadout(),
            "{args:?}: the loadout differs from Go's, reviewed"
        );
        assert_eq!(ran.stderr, "", "{args:?}");
    }
}

// Go: `ltk: unknown format "json" (supported: yaml)`, exit 1, nothing on
// stdout; in text, though json was asked for.
#[test]
fn test_the_loadout_refuses_format_json_in_the_families_envelope() {
    let ran = run(&["loadout", "--format", "json"]);
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-loadout-format");
}

// `--json` is no flag of ltk's: Go's `ltk: unknown flag: --json`, exit 1
// (not clap's 2), wherever it stands beside a --format.
#[test]
fn test_the_loadout_refuses_the_json_flag_in_the_families_envelope() {
    let ran = run(&["loadout", "--json"]);
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-unknown-flag");
}

// Go: `ltk: unknown format "text" (supported: yaml)`, exit 1.
#[test]
fn test_the_loadout_refuses_format_text_in_the_families_envelope() {
    let ran = run(&["loadout", "--format", "text"]);
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-loadout-format");
}

// Go answers `version --format yaml` in YAML: name, version and
// lock_protocol, in that order.
#[test]
fn test_version_answers_format_yaml_as_go_does() {
    assert_answers_as_go(&["version", "--format", "yaml"]);
    let ran = run(&["version", "--format", "yaml"]);
    assert_eq!(
        ran.stdout,
        format!(
            "name: {}\nversion: {}\nlock_protocol: 2\n",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        )
    );
}

// Go's cobra line, `ltk version <version>`, for `--version` and `-v` on
// the root command.
#[test]
fn test_the_version_flag_prints_gos_line() {
    for flag in ["--version", "-v"] {
        assert_answers_as_go(&[flag]);
        let ran = run(&[flag]);
        assert_eq!(
            ran.stdout,
            format!(
                "{} version {}\n",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION")
            ),
            "{flag}"
        );
    }
}

// Every recorded case of Go's S0 surface: each format of `version`, Go's
// format names (case and spaces ignored, `md`, `yml`, `txt`), the last
// --format winning, words after a command ignored, the usage errors'
// words, Go's quoting, the error envelope a structured --format given
// before the error asks for, and the help, all as Go answers them, but
// for the cases fixtures/divergences.yaml lists, which must answer
// otherwise (the help, which lists only the commands and flags this
// binary has).
#[test]
fn test_every_recorded_go_case_answers_as_go_does_but_the_divergences() {
    let cases = go_surface();
    assert!(cases.len() > 150, "the recorded surface is there");
    for case in &cases {
        if surface_divergences(&case.args).is_empty() {
            assert_answers_as(case);
        } else {
            let args: Vec<&str> = case.args.iter().map(String::as_str).collect();
            let ran = run(&args);
            let exit = guard_cli::parity::divergences()
                .iter()
                .filter(|d| d.surface.contains(&case.args))
                .find_map(|d| d.exit)
                .unwrap_or(case.code);
            assert_eq!(ran.code, i32::from(exit), "{args:?}: exit code");
            assert!(
                (as_ours(&case.stdout), as_ours(&case.stderr)) != (ran.stdout, ran.stderr)
                    || i32::from(exit) != i32::from(case.code),
                "{args:?} is listed as a divergence but answers as Go does"
            );
        }
    }
}

// The probes ctxloom runs at boot write nothing under HOME, nor in the
// directory they run in (here the same one): no log, no state, no lock.
#[test]
fn test_no_probe_writes_under_home() {
    for args in [
        &["version", "--format", "json"][..],
        &["version", "--format", "text"],
        &["version", "--format", "yaml"],
        &["--version"],
        &["loadout", "--format", "yaml"],
    ] {
        let home = Temp::new();
        let ran = run_in(home.path(), args);
        assert!(ran.ok, "{args:?}: {}", ran.stderr);
        let written = disk::read_dir(home.path()).unwrap();
        assert_eq!(written.len(), 0, "{args:?} writes nothing: {written:?}");
    }
}

// `config schema` prints the JSON Schema of the generation asked for, the
// current one by default, from the real binary.
#[test]
fn test_config_schema_prints_the_schema_of_a_generation() {
    let title = |args: &[&str]| {
        let ran = run(args);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.stderr);
        let schema: serde_json::Value = serde_json::from_str(&ran.stdout).expect("a JSON document");
        assert_eq!(
            schema["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        schema["title"].as_str().expect("a title").to_string()
    };
    assert_eq!(title(&["config", "schema"]), "ltk config, generation 2");
    for generation in 0..=2 {
        assert_eq!(
            title(&[
                "config",
                "schema",
                "--schema-version",
                &generation.to_string()
            ]),
            format!("ltk config, generation {generation}")
        );
    }
}

#[test]
fn test_config_schema_of_a_generation_there_is_none_of_is_refused() {
    let ran = run(&["config", "schema", "--schema-version", "3"]);
    assert_eq!((ran.code, ran.stdout.as_str()), (48, ""));
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr).expect("the envelope");
    assert_eq!(envelope["code"], "guard-cli-no-such-schema");
    assert_eq!(
        envelope["message"],
        "no schema for config generation 3 (the generations are 0 to 2)"
    );
}
