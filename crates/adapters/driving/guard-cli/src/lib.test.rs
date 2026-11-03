//! The reviewed loadout fixture, checked on its own: every correction
//! applies, and the fragment's content_hash is what ctxloom computes from
//! the content. The binary's acceptance tests hold the printed loadout to
//! it (crates/root/bin/ltk's companion.test.rs).

use sha2::{Digest, Sha256};

#[path = "../fixtures/reviewed.rs"]
mod reviewed;

const GO_LOADOUT: &str = include_str!("../fixtures/go/loadout.yaml");

/// The `ltk` fragment's content and recorded content_hash in `loadout`.
fn fragment(loadout: &str) -> (String, String) {
    let doc = angzarr_yaml::parse(loadout).expect("the loadout parses");
    let ltk = doc
        .get("run")
        .and_then(|run| run.get("fragments"))
        .and_then(|fragments| fragments.get("ltk"))
        .expect("run.fragments.ltk");
    let field = |name: &str| {
        ltk.get(name)
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("run.fragments.ltk.{name}"))
            .to_string()
    };
    (field("content"), field("content_hash"))
}

/// ctxloom's content hash (Go's bundles.hashContent): `sha256:` and the
/// hex digest of the content's bytes.
fn content_hash(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256:{hex}")
}

#[test]
fn test_every_reviewed_correction_applies_once_to_gos_loadout() {
    let reviewed = reviewed::loadout();
    assert_ne!(reviewed, GO_LOADOUT, "the corrections change Go's text");
}

// The method is ctxloom's: Go's own fixture records the hash of its own
// content.
#[test]
fn test_gos_fragment_records_the_hash_ctxloom_computes() {
    let (content, recorded) = fragment(GO_LOADOUT);
    assert_eq!(recorded, content_hash(&content));
}

// A correction to the fragment's content carries its hash with it, so
// ctxloom does not take the distilled copy for stale.
#[test]
fn test_the_reviewed_fragments_content_hash_is_its_contents() {
    let (content, recorded) = fragment(&reviewed::loadout());
    assert_eq!(recorded, content_hash(&content));
}

// ------------------------------------------------------------ Go's surface

/// The command line a binary builds from this crate: its globals and
/// commands, as crates/root/bin/ltk's.
#[derive(clap::Parser, Debug)]
#[command(name = "ltk")]
struct Cli {
    #[command(flatten)]
    globals: super::Globals,
    #[command(subcommand)]
    command: super::Command,
}

/// One case of Go ltk's recorded surface.
#[derive(serde::Deserialize, Debug)]
struct GoCase {
    args: Vec<String>,
    code: u8,
    stdout: String,
    stderr: String,
}

#[derive(serde::Deserialize)]
struct GoVersion {
    version: String,
    lock_protocol: u32,
}

fn go_version() -> GoVersion {
    serde_json::from_str(include_str!("../fixtures/go/version.json")).expect("Go's version")
}

/// The context of the Go ltk the surface was recorded from, off a
/// terminal, as it was recorded.
fn go_context() -> super::Context {
    let go = go_version();
    super::Context {
        program: "ltk",
        version: Box::leak(go.version.into_boxed_str()),
        lock_protocol: go.lock_protocol,
        stdout: super::Stdout::Redirected,
    }
}

/// `args` parsed and run as a binary does: the exit code, stdout and
/// stderr.
fn answer(args: &[String], context: &super::Context) -> (u8, String, String) {
    let catalog = super::catalog(&[]).expect("the catalog");
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    let code = match super::parse::<Cli>(words, context, &catalog, &mut out, &mut err) {
        Ok(Cli { globals, command }) => {
            super::run(command, globals, context, &catalog, &mut out, &mut err)
        }
        Err(code) => code,
    };
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).expect("UTF-8");
    (code, text(out), text(err))
}

// The library answers every recorded case as Go does, byte for byte.
#[test]
fn test_every_recorded_go_case_answers_as_go_does() {
    let context = go_context();
    let cases: Vec<GoCase> = include_str!("../fixtures/go/surface.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect();
    assert!(cases.len() > 30, "the recorded surface is there");
    for case in cases {
        let (code, stdout, stderr) = answer(&case.args, &context);
        assert_eq!(code, case.code, "{:?}: exit code: {stderr}", case.args);
        assert_eq!(stdout, case.stdout, "{:?}: stdout", case.args);
        assert_eq!(stderr, case.stderr, "{:?}: stderr", case.args);
    }
}

// The loadout printed is the reviewed one, with no format and in yaml.
#[test]
fn test_the_loadout_is_gos_reviewed() {
    assert_eq!(super::LOADOUT, reviewed::loadout());
    for args in [&["loadout"][..], &["loadout", "--format", "yaml"]] {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (code, stdout, stderr) = answer(&args, &go_context());
        assert_eq!((code, stderr.as_str()), (0, ""), "{args:?}");
        assert!(stdout == super::LOADOUT, "{args:?}");
    }
}

// No command at all is answered with the help, exit 0, as Go answers.
#[test]
fn test_no_command_is_answered_with_the_help() {
    for args in [&[][..], &["--format", "json"]] {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let (code, stdout, stderr) = answer(&args, &go_context());
        assert_eq!((code, stderr.as_str()), (0, ""), "{args:?}");
        assert!(stdout.contains("Usage:"), "{args:?}: {stdout}");
        assert!(stdout.contains("loadout"), "{args:?}: {stdout}");
    }
    let (code, stdout, _) = answer(&["--help".to_string()], &go_context());
    assert_eq!(code, 0);
    assert!(stdout.contains("Usage:"), "{stdout}");
}

// On a terminal `version` answers in text, off one in JSON.
#[test]
fn test_version_answers_in_text_on_a_terminal() {
    let context = super::Context {
        stdout: super::Stdout::Terminal,
        ..go_context()
    };
    let (code, stdout, _) = answer(&["version".to_string()], &context);
    assert_eq!(code, 0);
    assert_eq!(stdout, format!("{}\n", context.version));
}

/// A writer that refuses every write.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "broken pipe",
        ))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// An answer that cannot be written is the output error, exit 1.
#[test]
fn test_an_unwritable_answer_is_the_output_error() {
    let catalog = super::catalog(&[]).expect("the catalog");
    let context = go_context();
    for command in [
        super::Command::Version { ignored: vec![] },
        super::Command::Loadout { ignored: vec![] },
    ] {
        let mut err = Vec::new();
        let code = super::run(
            command.clone(),
            super::Globals::default(),
            &context,
            &catalog,
            &mut Broken,
            &mut err,
        );
        assert_eq!(code, 1, "{command:?}");
        assert_eq!(
            String::from_utf8(err).unwrap(),
            "ltk: cannot write the output: broken pipe\n",
            "{command:?}"
        );
    }
}

// A usage error Go has no words of its own for (clap's other kinds: none
// a UTF-8 command line of S0's reaches) is clap's words whole.
#[test]
fn test_another_usage_error_is_claps_words() {
    let e = clap::Error::raw(clap::error::ErrorKind::ArgumentConflict, "they clash\n");
    assert_eq!(
        super::usage(&e, &go_context()),
        super::CliError::Usage {
            detail: e.render().to_string()
        }
    );
}

// A flag's value missing is pflag's "needs an argument"; a value clap
// refused is not (none of S0's does: --format takes any word).
#[test]
fn test_only_a_missing_value_needs_an_argument() {
    use clap::error::{ContextKind, ContextValue, ErrorKind};

    let refused = |value: &str| {
        let mut e = clap::Error::new(ErrorKind::InvalidValue);
        e.insert(
            ContextKind::InvalidArg,
            ContextValue::String("--format <FORMAT>".to_string()),
        );
        e.insert(
            ContextKind::InvalidValue,
            ContextValue::String(value.to_string()),
        );
        super::usage(&e, &go_context())
    };
    assert_eq!(
        refused(""),
        super::CliError::NeedsArgument {
            flag: "--format".to_string()
        }
    );
    assert!(
        matches!(refused("bogus"), super::CliError::Usage { .. }),
        "{:?}",
        refused("bogus")
    );
}
