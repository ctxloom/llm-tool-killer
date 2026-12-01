//! The config's generations: the shapes older clients wrote read as their
//! generation-2 form, each step does what Go's fix texts say, a file is
//! written upgraded only when asked, and a backup is made first.

use coded_diagnostic::{Arg, Diagnostic};
use file_system::Fs;

use super::tests::{at, meaning, parse, refused, tree};
use super::{load, read, write_upgrades, Upgraded, CURRENT, OLDEST};

/// `old` and `new` read as one config.
fn same(old: &str, new: &str) {
    let (old_config, new_config) = (
        parse(None, old).unwrap_or_else(|e| panic!("{old:?}: {e}")),
        parse(None, new).unwrap_or_else(|e| panic!("{new:?}: {e}")),
    );
    assert_eq!(meaning(&old_config), meaning(&new_config), "{old:?}");
}

const GIT_PUSH: &str = "  - id: a\n    message: no\n    match: {command: [git, push]}\n";

// The extension's `version: 1` is no stamp (generation 0): the key is
// dropped, and the file means what its generation-2 form means.
#[test]
fn test_the_extensions_version_key_reads_as_its_generation_2_form() {
    same(
        &format!("version: 1\nrules:\n{GIT_PUSH}"),
        &format!("schema_version: 2\nrules:\n{GIT_PUSH}"),
    );
}

#[test]
fn test_a_scalar_command_reads_as_its_words_escaped() {
    let rule = |command: &str| {
        format!("rules:\n  - id: a\n    message: no\n    match: {{command: {command}}}\n")
    };
    same(&rule("git push"), &rule("[git, push]"));
    same(&rule("go test ./..."), &rule(r"[go, test, '\./\.\.\.']"));
    same(
        &format!("schema_version: 1\n{}", rule("git push")),
        &format!("schema_version: 2\n{}", rule("[git, push]")),
    );
}

#[test]
fn test_a_scalar_path_reads_as_a_one_item_list() {
    let rule = |path: &str| {
        format!("path_rules:\n  - id: p\n    message: no\n    match: {{path: {path}}}\n")
    };
    same(&rule("'*.lock'"), &rule("['*.lock']"));
}

// Go's fix text: "append one '.*' operand pattern to match.command per
// required operand".
#[test]
fn test_min_operands_appends_one_wildcard_operand_each() {
    let rule = |body: &str| format!("rules:\n  - id: a\n    message: no\n    match: {{{body}}}\n");
    same(
        &rule("command: [git, add], min_operands: 2"),
        &rule("command: [git, add, '.*', '.*']"),
    );
    // No command: any program, then the operands.
    same(&rule("min_operands: 1"), &rule("command: ['.*', '.*']"));
}

// Go's fix text: "use unless with a regex shape": an argument that contains
// the text is an argument the anchored pattern `.*text.*` meets.
#[test]
fn test_unless_arg_contains_becomes_unless_patterns_after_the_ones_written() {
    let rule = |body: &str| {
        format!(
            "rules:\n  - id: a\n    message: no\n    match: {{command: [git, commit], {body}}}\n"
        )
    };
    same(
        &rule("unless_arg_contains: ['@', 'a.b']"),
        &rule(r"unless: ['.*@.*', '.*a\.b.*']"),
    );
    same(
        &rule("unless: [x], unless_arg_contains: ['@']"),
        &rule("unless: [x, '.*@.*']"),
    );
}

// Go's fix text: "a file-edit rule is its own kind; move this rule under
// path_rules". The rule keeps its place among the path rules, after those
// already there.
#[test]
fn test_a_command_rule_with_only_a_path_moves_to_path_rules() {
    same(
        &format!(
            "schema_version: 1\nrules:\n{GIT_PUSH}  - id: lock\n    message: no\n    match: {{path: '*.lock'}}\npath_rules:\n  - id: p\n    message: no\n    match: {{path: [x]}}\n"
        ),
        &format!(
            "schema_version: 2\nrules:\n{GIT_PUSH}path_rules:\n  - id: p\n    message: no\n    match: {{path: [x]}}\n  - id: lock\n    message: no\n    match: {{path: ['*.lock']}}\n"
        ),
    );
}

// What no generation-2 form can say is refused, with the line that tells
// what to write, as before.
#[test]
fn test_a_step_that_cannot_say_it_refuses_with_gos_fix_line() {
    let rule = |body: &str| {
        format!("schema_version: 1\nrules:\n  - id: a\n    message: no\n    match: {{{body}}}\n")
    };
    // `exact` would turn "at least" into "exactly".
    assert_eq!(
        refused(&rule("command: [git], align: exact, min_operands: 1")),
        "command-rules-removed-min-operands"
    );
    // A path beside command keys is two kinds of rule in one.
    assert_eq!(
        refused(&rule("command: [git], path: ['*.lock']")),
        "command-rules-removed-match-path"
    );
}

// A generation-2 file is decoded strictly: a removed form is refused for
// its replacement, an unknown key for being one.
#[test]
fn test_a_generation_2_file_refuses_what_older_generations_migrate() {
    for (body, code) in [
        ("command: git", "command-rules-removed-scalar-command"),
        (
            "command: [git], min_operands: 1",
            "command-rules-removed-min-operands",
        ),
        (
            "command: [git], unless_arg_contains: [x]",
            "command-rules-removed-unless-arg-contains",
        ),
        ("path: ['*.lock']", "command-rules-removed-match-path"),
    ] {
        let text = format!(
            "schema_version: 2\nrules:\n  - id: a\n    message: no\n    match: {{{body}}}\n"
        );
        assert_eq!(refused(&text), code, "{body}");
    }
    assert_eq!(
        refused("schema_version: 2\nversion: 1\n"),
        "rules-config-decode"
    );
}

#[test]
fn test_the_generations_are_0_to_2() {
    assert_eq!((OLDEST, CURRENT), (0, 2));
}

/// The migration `text` goes through, as (from, steps run).
fn steps(text: &str) -> (u32, Vec<u32>) {
    let fs = tree(&[("/w/c.yaml", text)], &[], "/w");
    let loaded = load(&fs, &at("/w/c.yaml")).expect("loads");
    (loaded.from(), loaded.applied().to_vec())
}

#[test]
fn test_each_generation_runs_the_steps_above_it() {
    assert_eq!(steps("version: 1\n"), (0, vec![0, 1]));
    assert_eq!(steps("rules: []\n"), (0, vec![0, 1]));
    assert_eq!(steps("schema_version: 0\n"), (0, vec![0, 1]));
    assert_eq!(steps("schema_version: 1\n"), (1, vec![1]));
    assert_eq!(steps("schema_version: 2\n"), (2, vec![]));
}

const OLD_FILE: &str = "# the client's rules\nversion: 1\nrules:\n  # no pushes\n  - id: a\n    message: no\n    match:\n      command: git push\n";

// Reading migrates in memory and writes nothing: the Go ltk refuses a
// generation-2 file, so no read may rewrite a config.
#[test]
fn test_reading_an_old_file_leaves_it_as_it_was() {
    let fs = tree(&[("/w/.ltk.yaml", OLD_FILE)], &[], "/w");
    assert!(read(&fs, &at("/w/.ltk.yaml")).is_ok());
    assert!(load(&fs, &at("/w/.ltk.yaml")).is_ok());
    assert_eq!(fs.read_to_string(&at("/w/.ltk.yaml")).unwrap(), OLD_FILE);
    let names: Vec<_> = fs
        .read_dir(&at("/w"))
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, [std::ffi::OsString::from(".ltk.yaml")]);
}

// Written upgraded on request: a backup first, the stamp, the old shapes
// gone, the comments kept, and the file reads as it did.
#[test]
fn test_write_upgrades_replaces_the_file_after_a_backup() {
    let fs = tree(&[("/w/.ltk.yaml", OLD_FILE)], &[], "/w");
    let path = at("/w/.ltk.yaml");
    let before = meaning(&read(&fs, &path).unwrap());
    let loaded = load(&fs, &path).unwrap();
    let Upgraded::Written { backup } = write_upgrades(&fs, &loaded).expect("written") else {
        panic!("an old file is written");
    };
    assert_eq!(backup, tidemark_files::backup_path(&path, 0));
    assert_eq!(fs.read_to_string(&backup).unwrap(), OLD_FILE);
    let text = fs.read_to_string(&path).unwrap();
    assert!(text.contains("schema_version: 2"), "{text}");
    assert!(!text.contains("version: 1"), "{text}");
    assert!(
        text.contains("# the client's rules") && text.contains("# no pushes"),
        "{text}"
    );
    assert!(text.contains("- git") && text.contains("- push"), "{text}");
    assert_eq!(meaning(&read(&fs, &path).unwrap()), before);
    assert_eq!(steps(&text), (2, vec![]));
}

#[test]
fn test_write_upgrades_of_a_current_file_writes_nothing() {
    let current = "schema_version: 2\nrules: []\n";
    let fs = tree(&[("/w/.ltk.yaml", current)], &[], "/w");
    let loaded = load(&fs, &at("/w/.ltk.yaml")).unwrap();
    assert_eq!(write_upgrades(&fs, &loaded), Ok(Upgraded::Current));
    assert_eq!(fs.read_to_string(&at("/w/.ltk.yaml")).unwrap(), current);
    assert_eq!(fs.read_dir(&at("/w")).unwrap().len(), 1);
}

// A backup is never overwritten, and then the file is not touched.
#[test]
fn test_write_upgrades_never_overwrites_a_backup() {
    let fs = tree(
        &[("/w/.ltk.yaml", OLD_FILE), ("/w/.ltk.yaml.pre-0", "mine\n")],
        &[],
        "/w",
    );
    let loaded = load(&fs, &at("/w/.ltk.yaml")).unwrap();
    let error = write_upgrades(&fs, &loaded).expect_err("refused");
    assert_eq!(error.code(), "rules-config-upgrade-failed");
    assert!(
        error
            .args()
            .iter()
            .any(|(name, arg)| *name == "path"
                && matches!(arg, Arg::Str(p) if p.ends_with(".ltk.yaml"))),
        "{:?}",
        error.args()
    );
    assert_eq!(fs.read_to_string(&at("/w/.ltk.yaml")).unwrap(), OLD_FILE);
    assert_eq!(
        fs.read_to_string(&at("/w/.ltk.yaml.pre-0")).unwrap(),
        "mine\n"
    );
}

// Every generation's step reaches a file the write reads back as the
// same config: the shapes the steps rewrite, written.
#[test]
fn test_every_step_writes_a_file_that_reads_back_the_same() {
    for old in [
        "rules:\n  - id: a\n    message: no\n    match: {command: go test ./...}\n",
        "path_rules:\n  - id: p\n    message: no\n    match: {path: '*.lock'}\n",
        "rules:\n  - id: a\n    message: no\n    match: {command: [git, add], min_operands: 2}\n",
        "rules:\n  - id: a\n    message: no\n    match: {command: [git, commit], unless_arg_contains: ['@']}\n",
        "schema_version: 1\nrules:\n  - id: lock\n    message: no\n    match: {path: ['*.lock']}\n",
        "defaults: {repeat_window_seconds: 30}\nrules:\n  - id: a\n    mode: confirm\n    message: no\n    match: {command: [git, push]}\n",
    ] {
        let fs = tree(&[("/w/c.yaml", old)], &[], "/w");
        let path = at("/w/c.yaml");
        let before = meaning(&read(&fs, &path).unwrap());
        let loaded = load(&fs, &path).unwrap();
        write_upgrades(&fs, &loaded).unwrap_or_else(|e| panic!("{old:?}: {e}"));
        assert_eq!(meaning(&read(&fs, &path).unwrap()), before, "{old:?}");
        assert_eq!(steps(&fs.read_to_string(&path).unwrap()).0, 2, "{old:?}");
    }
}

// `defaults.log_denials` is a key of the current generation, added to it
// without a step: generation 2 reads it, and the generations that are Go's
// schema (0 and 1) refuse it as Go does.
#[test]
fn test_log_denials_is_a_generation_2_key_and_needs_no_step() {
    let on = parse(None, "schema_version: 2\ndefaults: {log_denials: true}\n").expect("reads");
    assert!(on.defaults.log_denials);
    let off = parse(None, "schema_version: 2\ndefaults: {log_denials: false}\n").expect("reads");
    assert!(!off.defaults.log_denials);
    for stamp in ["", "schema_version: 0\n", "schema_version: 1\n"] {
        let text = format!("{stamp}defaults: {{log_denials: true}}\n");
        assert_eq!(refused(&text), "rules-config-decode", "{stamp:?}");
    }
    // The current generation is still 2: nothing was added to the chain.
    assert_eq!(
        steps("schema_version: 2\ndefaults: {log_denials: true}\n"),
        (2, vec![])
    );
    // A file migrated from an older generation holds no such key, and reads
    // with logging off.
    let migrated = parse(None, "schema_version: 1\ndefaults: {shell: bash}\n").expect("reads");
    assert!(!migrated.defaults.log_denials);
}
