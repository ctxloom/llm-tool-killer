//! Acceptance: the companion contract, as ctxloom reads it from the real
//! binary. `version --format json` is fed to a port of the parsing ctxloom
//! does at boot (Go's cliversion.ParseInfo and Parse, and its lock
//! reaper's protocol check), `version` in text is the bare version, and
//! `loadout --format yaml` is Go's document with the reviewed corrections
//! applied; every other format of the loadout is refused, coded, exit 1.

use angzarr_diagnostic::Diagnostic;
use guard_cli::CliError;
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

/// What a refusal leaves: exit 1 and nothing on stdout.
fn assert_refused(ran: &Ran, what: &str) {
    assert_eq!(ran.code, 1, "{what}: exit 1: {}", ran.stderr);
    assert_eq!(ran.stdout, "", "{what}: nothing on stdout");
}

/// The binary's catalog message for `error`, as a text-format error line
/// says it.
fn message(error: &CliError) -> String {
    super::super::catalog()
        .expect("the binary's catalog")
        .message(error)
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

#[test]
fn test_the_loadout_probe_prints_gos_document_reviewed() {
    let ran = run(&["loadout", "--format", "yaml"]);
    assert!(ran.ok, "{}", ran.stderr);
    assert!(
        ran.stdout == reviewed::loadout(),
        "the loadout differs from Go's, reviewed"
    );
    assert_eq!(ran.stderr, "");
}

// An explicit `--format json` is refused, and the refusal is in the format
// asked: its envelope on stderr, coded, naming the format.
#[test]
fn test_the_loadout_refuses_format_json_with_its_coded_envelope() {
    let ran = run(&["loadout", "--format", "json"]);
    assert_refused(&ran, "loadout --format json");
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr)
        .unwrap_or_else(|e| panic!("an envelope on stderr ({e}): {:?}", ran.stderr));
    let refused = CliError::LoadoutFormat {
        format: "json".to_string(),
    };
    assert_eq!(envelope["code"], refused.code(), "{envelope}");
    assert_eq!(envelope["args"]["format"], "json", "{envelope}");
}

// `--json` is no flag of ltk's (Go has none; D28's formats are `--format`'s):
// on `loadout` it is a usage error, exit 1 as Go's, not clap's 2. Coded:
// under an explicit `--format json` its envelope carries the usage code.
#[test]
fn test_the_loadout_refuses_the_json_flag_as_a_usage_error() {
    let ran = run(&["loadout", "--json"]);
    assert_refused(&ran, "loadout --json");
    assert!(ran.stderr.contains("--json"), "{}", ran.stderr);

    let ran = run(&["loadout", "--json", "--format", "json"]);
    assert_refused(&ran, "loadout --json --format json");
    let envelope: serde_json::Value = serde_json::from_str(&ran.stderr)
        .unwrap_or_else(|e| panic!("an envelope on stderr ({e}): {:?}", ran.stderr));
    let usage = CliError::Usage {
        detail: String::new(),
    };
    assert_eq!(envelope["code"], usage.code(), "{envelope}");
}

// ADDITION: text is refused too, and a refusal not asked for in JSON is
// `ltk: <catalog message>` on stderr (plan §4.1.3), off a terminal as on.
#[test]
fn test_the_loadout_refuses_format_text_on_one_line() {
    let ran = run(&["loadout", "--format", "text"]);
    assert_refused(&ran, "loadout --format text");
    let refused = CliError::LoadoutFormat {
        format: "text".to_string(),
    };
    assert_eq!(
        ran.stderr,
        format!("{}: {}\n", env!("CARGO_PKG_NAME"), message(&refused))
    );
}

// ADDITION (D28): yaml is the loadout's alone; `version --format yaml`,
// which Go answers in YAML, is refused with presentation's unknown format.
#[test]
fn test_version_refuses_format_yaml() {
    let ran = run(&["version", "--format", "yaml"]);
    assert_refused(&ran, "version --format yaml");
    let refused = CliError::Format(angzarr_presentation::UnknownFormat {
        value: "yaml".to_string(),
    });
    assert_eq!(
        ran.stderr,
        format!("{}: {}\n", env!("CARGO_PKG_NAME"), message(&refused))
    );
}

// The probes ctxloom runs at boot write nothing under HOME, nor in the
// directory they run in (here the same one): no log, no state, no lock.
#[test]
fn test_no_probe_writes_under_home() {
    for args in [
        &["version", "--format", "json"][..],
        &["version", "--format", "text"],
        &["loadout", "--format", "yaml"],
    ] {
        let home = Temp::new();
        let ran = run_in(home.path(), args);
        assert!(ran.ok, "{args:?}: {}", ran.stderr);
        let written = disk::read_dir(home.path()).unwrap();
        assert_eq!(written.len(), 0, "{args:?} writes nothing: {written:?}");
    }
}
