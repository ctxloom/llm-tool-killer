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
    let doc = serde_saphyr::from_str::<serde_json::Value>(loadout).expect("the loadout parses");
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

use crate::parity::{go_surface, go_version, surface_divergences};

/// The context of the Go ltk the surface was recorded from, off a
/// terminal, as it was recorded.
fn go_context() -> super::Context {
    super::Context {
        program: "ltk",
        version: Box::leak(go_version().into_boxed_str()),
        lock_protocol: 2,
        stdout: super::Stdout::Redirected,
    }
}

/// The schemas of a binary that has none: Go ltk has no `config schema`.
struct NoSchemas;

impl super::Schemas for NoSchemas {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        std::ops::RangeInclusive::new(1, 0)
    }

    fn render(&self, _: u32) -> Option<String> {
        None
    }
}

/// `args` parsed and run as a binary does: the exit code, stdout and
/// stderr.
fn answer_with(
    args: &[String],
    context: &super::Context,
    out: &mut dyn std::io::Write,
) -> (u8, String) {
    let catalog = super::catalog(&[]).expect("the catalog");
    let mut err = Vec::new();
    let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
    let code = match super::parse(words, context, &catalog, out, &mut err) {
        Ok(invocation) => crate::testing::with_wiring(&NoSchemas, |wiring| {
            super::run(invocation, context, wiring, &catalog, out, &mut err)
        }),
        Err(code) => code,
    };
    (code, String::from_utf8(err).expect("UTF-8"))
}

fn answer(args: &[String], context: &super::Context) -> (u8, String, String) {
    let mut out = Vec::new();
    let (code, err) = answer_with(args, context, &mut out);
    (code, String::from_utf8(out).expect("UTF-8"), err)
}

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| a.to_string()).collect()
}

// The library answers every recorded case as Go does, byte for byte, but
// the cases fixtures/divergences.yaml lists.
#[test]
fn test_every_recorded_go_case_answers_as_go_does_but_the_divergences() {
    let context = go_context();
    let cases = go_surface();
    assert!(cases.len() > 150, "the recorded surface is there");
    for case in cases
        .iter()
        .filter(|c| surface_divergences(&c.args).is_empty())
    {
        let (code, stdout, stderr) = answer(&case.args, &context);
        assert_eq!(code, case.code, "{:?}: exit code: {stderr}", case.args);
        assert_eq!(stdout, case.stdout, "{:?}: stdout", case.args);
        assert_eq!(stderr, case.stderr, "{:?}: stderr", case.args);
    }
}

// A case listed as a divergence is one: recorded, and answered with Go's
// exit code but other output. A listing that no longer diverges is stale.
#[test]
fn test_every_listed_divergence_is_one() {
    let context = go_context();
    let cases = go_surface();
    for divergence in crate::parity::divergences() {
        assert!(!divergence.ruling.is_empty(), "{}: a ruling", divergence.id);
        for args in &divergence.surface {
            let case = cases
                .iter()
                .find(|case| &case.args == args)
                .unwrap_or_else(|| panic!("{}: {args:?} is not recorded", divergence.id));
            let (code, stdout, stderr) = answer(args, &context);
            assert_eq!(
                code,
                divergence.exit.unwrap_or(case.code),
                "{}: {args:?}: exit code",
                divergence.id
            );
            assert!(
                (stdout, stderr) != (case.stdout.clone(), case.stderr.clone())
                    || divergence.exit.is_some_and(|exit| exit != case.code),
                "{}: {args:?} answers as Go does",
                divergence.id
            );
        }
    }
}

// The loadout printed is the reviewed one, with no format and in yaml.
#[test]
fn test_the_loadout_is_gos_reviewed() {
    assert_eq!(super::LOADOUT, reviewed::loadout());
    for args in [&["loadout"][..], &["loadout", "--format", "yaml"]] {
        let (code, stdout, stderr) = answer(&words(args), &go_context());
        assert_eq!((code, stderr.as_str()), (0, ""), "{args:?}");
        assert!(stdout == super::LOADOUT, "{args:?}");
    }
}

// On a terminal `version` answers in text, off one in JSON.
#[test]
fn test_version_answers_in_text_on_a_terminal() {
    let context = super::Context {
        stdout: super::Stdout::Terminal,
        ..go_context()
    };
    let (code, stdout, _) = answer(&words(&["version"]), &context);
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

// An answer that cannot be written is the output error, a failure (exit
// 32): on one line, or in the family's envelope when json is what the root's
// --format asked for (or what stdout off a terminal gets).
#[test]
fn test_an_unwritable_answer_is_the_output_error() {
    for (args, text) in [
        (&["version", "--format", "text"][..], true),
        (&["loadout"], false),
        (&["--format", "json", "version"], false),
        (&["version", "--format", "yaml"], false),
        (&["--format", "toml", "version"], false),
    ] {
        let (code, err) = answer_with(&words(args), &go_context(), &mut Broken);
        assert_eq!(code, 32, "{args:?}");
        if text {
            assert_eq!(
                err, "ltk: cannot write the output: broken pipe\n",
                "{args:?}"
            );
        } else {
            let envelope: serde_json::Value = serde_json::from_str(&err).expect("the envelope");
            assert_eq!(envelope["code"], "guard-cli-output", "{args:?}");
            assert_eq!(envelope["message"], "cannot write the output: broken pipe");
        }
    }
}

// A command's words that are no flag's reach it, and are ignored; the root's
// --format reaches every command that does not shadow it, and `loadout`'s
// own is its, defaulting to yaml.
#[test]
fn test_each_command_reads_its_own_flags() {
    let context = go_context();
    let catalog = super::catalog(&[]).expect("the catalog");
    let parsed = |args: &[&str]| {
        let words = std::iter::once("ltk".into()).chain(args.iter().map(Into::into));
        super::parse(words, &context, &catalog, &mut Vec::new(), &mut Vec::new())
    };
    let invocation = |command, format: Option<&str>| super::Invocation {
        command,
        globals: super::Globals {
            format: format.map(str::to_string),
        },
    };
    assert_eq!(
        parsed(&["--format", "toml", "version", "x"]),
        Ok(invocation(super::Command::Version, Some("toml")))
    );
    assert_eq!(
        parsed(&["version"]),
        Ok(invocation(super::Command::Version, None))
    );
    let loadout = |format: &str| super::Command::Loadout {
        format: format.to_string(),
    };
    assert_eq!(parsed(&["loadout"]), Ok(invocation(loadout("yaml"), None)));
    assert_eq!(
        parsed(&["--format", "json", "loadout"]),
        Ok(invocation(loadout("json"), None))
    );
    assert_eq!(parsed(&["--help"]), Err(0));
    assert_eq!(parsed(&["--bogus"]), Err(48));
}

// A case is matched to the divergences listing it, and to no other: the
// help to the four that change it, `version` to none.
#[test]
fn test_a_case_is_matched_to_the_divergences_listing_it() {
    assert_eq!(
        surface_divergences(&words(&["--help"])),
        words(&[
            "no-completion-command",
            "no-write-upgrades-flag",
            "commands-not-yet-ported",
            "config-commands",
            "manage-status-and-capabilities-commands",
            "log-command",
            "test-lock-commands",
            "config-schema-command"
        ])
    );
    assert_eq!(
        surface_divergences(&words(&["version", "--help"])),
        words(&["no-write-upgrades-flag"])
    );
    assert_eq!(
        surface_divergences(&words(&["version"])),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------- the loadout's reader

/// The loadout ctxloom's own reader (`library::loadout::parse_loadout`) is
/// documented to read: `fixtures/companion-loadout.md` is ctxloom's
/// docs/companion-loadout.md, whose key tables ctxloom holds to its parser by
/// a test. A key in none of its tables is skipped there and said, one notice
/// (`loadout-unknown-key`) for each.
const COMPANION_LOADOUT: &str = include_str!("../fixtures/companion-loadout.md");

/// The keys the page lists under `<!-- keys: <table> -->`.
fn keys_of(table: &str) -> Vec<String> {
    let marker = format!("<!-- keys: {table} -->");
    COMPANION_LOADOUT
        .lines()
        .skip_while(|line| *line != marker)
        .skip(1)
        .take_while(|line| line.starts_with('|'))
        .filter_map(|line| line.split('|').nth(1))
        .filter_map(|cell| cell.trim().strip_prefix('`')?.strip_suffix('`'))
        .map(str::to_string)
        .collect()
}

/// The keys of `value` (a mapping) that `table` does not list, each with
/// where it stands.
fn unknown(value: &serde_json::Value, table: &str, at: &str) -> Vec<String> {
    let listed = keys_of(table);
    assert!(!listed.is_empty(), "the page lists keys for {table}");
    value
        .as_object()
        .map(|map| {
            map.keys()
                .filter(|key| !listed.contains(key))
                .map(|key| format!("{at}.{key}"))
                .collect()
        })
        .unwrap_or_default()
}

/// Every key of the loadout `text` that ctxloom's reader would skip.
fn unknown_keys(text: &str) -> Vec<String> {
    let doc = serde_saphyr::from_str::<serde_json::Value>(text).expect("the loadout parses");
    let mut found = unknown(&doc, "top", "");
    let Some(run) = doc.get("run") else {
        return found;
    };
    found.extend(unknown(run, "run", "run"));
    let each = |section: &str, table: &str, found: &mut Vec<String>| {
        if let Some(items) = run.get(section).and_then(|v| v.as_object()) {
            for (name, item) in items {
                found.extend(unknown(item, table, &format!("run.{section}.{name}")));
            }
        }
    };
    each("fragments", "fragment", &mut found);
    each("commands", "command", &mut found);
    each("mcp", "mcp", &mut found);
    each("skills", "skill", &mut found);
    each("profiles", "profile", &mut found);
    if let Some(requires) = run.get("requires") {
        found.extend(unknown(requires, "requires", "run.requires"));
    }
    if let Some(hooks) = run.get("hooks") {
        found.extend(unknown(hooks, "hooks", "run.hooks"));
        for (event, list) in hooks.as_object().into_iter().flatten() {
            for (i, hook) in list.as_array().into_iter().flatten().enumerate() {
                found.extend(unknown(hook, "hook", &format!("run.hooks.{event}[{i}]")));
            }
        }
    }
    if let Some(init) = doc.get("init") {
        found.extend(unknown(init, "init", "init"));
        for (i, question) in init
            .get("questions")
            .and_then(|q| q.as_array())
            .into_iter()
            .flatten()
            .enumerate()
        {
            found.extend(unknown(
                question,
                "question",
                &format!("init.questions[{i}]"),
            ));
        }
    }
    found
}

// The loadout `ltk loadout --format yaml` prints says nothing ctxloom's
// reader would skip: it is read whole, with no unknown-key notice.
#[test]
fn test_the_loadout_has_no_key_ctxloom_would_skip() {
    assert_eq!(unknown_keys(super::LOADOUT), Vec::<String>::new());
}

// The check can fail: a key the page does not list is found, at any depth.
#[test]
fn test_an_unlisted_key_is_found_at_any_depth() {
    let text = "run:\n  version: 1.0.0\n  bogus: 1\n  fragments:\n    a:\n      content: x\n      extra: 1\n  hooks:\n    pre_tool:\n      - command: x\n        nope: 1\ninit:\n  setup_guidance: x\n  more: 1\n";
    assert_eq!(
        unknown_keys(text),
        [
            "run.bogus",
            "run.fragments.a.extra",
            "run.hooks.pre_tool[0].nope",
            "init.more"
        ]
    );
}

// ltk blocks nothing of its own: the sentence about releases says the
// project's rules may, in the fragment and in its distilled copy, and the
// claim that ltk blocks `git tag` is gone.
#[test]
fn test_the_loadout_does_not_say_ltk_blocks_git_tag() {
    assert!(!super::LOADOUT.contains("ltk blocks"));
    let sentence = "The project's rules may block release";
    assert_eq!(super::LOADOUT.matches(sentence).count(), 2);
    assert_eq!(
        super::LOADOUT
            .matches("commands such as `git tag`.")
            .count(),
        2
    );
}
