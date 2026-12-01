//! What ltk's loadout is: the reference document (`go/loadout.yaml`, which
//! `scripts/go-ltk-fixtures.sh` regenerates from the installed Go ltk), with
//! the factual corrections the owner reviews and approves applied (ruling
//! L10, held by this fixture until the shared bundle-schema repository of
//! the 10-21 companion contract exists).
//!
//! Each change is an exact `(old, new)` pair on the fixture's raw bytes, and
//! each `old` must occur exactly once: if Go rewords a sentence a pair
//! changes, the pair no longer matches and the parity tests fail until the
//! pair is reviewed again; if Go changes any other text, the expected text
//! changes and the byte comparison fails, as it would with no pairs at all.
//! A pair that changes the `ltk` fragment's `content` changes its
//! `distilled` copy the same way and its `content_hash` (the sha256 of the
//! content, as ctxloom computes it) with it.
//!
//! DRAFT (S0): the list awaits the owner's approval.

/// The reference loadout document, reviewed.
pub fn loadout() -> String {
    applied(include_str!("go/loadout.yaml"), LOADOUT)
}

pub const LOADOUT: &[(&str, &str)] = &[
    // 1. run.version: the bundle's content changes (2 to 7 below), so its
    // version does, as a fix: 1.1.0 to 1.1.1.
    ("  version: 1.1.0\n", "  version: 1.1.1\n"),
    // 2. run.description: the Rust ltk is built from its own repository's
    // binary crate, not from ctxloom's cmd/ltk.
    (
        "(built from github.com/ctxloom/ctxloom, cmd/ltk)",
        "(built from the ltk repository, crates/root/bin/ltk)",
    ),
    // 3. run.installation: the Rust ltk has no brew tap, install script or
    // `go install`; `just install` puts it in ~/.local/share/ltk-rs/bin
    // (ruling L11), first on PATH.
    (
        "    The ctxloom install script and `brew install ctxloom/tap/ltk` ship the ltk\n    \
         binary (fallback: go install github.com/ctxloom/ctxloom/cmd/ltk@latest).\n",
        "    `just install` in the ltk repository installs the ltk binary in\n    \
         ~/.local/share/ltk-rs/bin, which must come first on PATH.\n",
    ),
    // 4. The fragment's content: ltk blocks nothing of its own, no rule it
    // ships names `git tag` or a release command (the default rules,
    // sample.ltk.yaml, name neither); the project's own rules may.
    (
        "        - **Agents do not cut releases.** ltk blocks `git tag` and release\n          \
         commands. Prepare the version bump and PR; a human (or CI) cuts the tag.\n",
        "        - **Agents do not cut releases.** The project's rules may block release\n          \
         commands such as `git tag`. Prepare the version bump and PR; a human (or\n          \
         CI) cuts the tag.\n",
    ),
    // 5. The fragment's content_hash: the sha256 of the content 4 changed.
    (
        "      content_hash: sha256:e5de94d1856dd8ab77f9a1a014158e14994734417ca5f04fd8417dbd099f8e61\n",
        "      content_hash: sha256:76e6615e2221afa07e6a44cad111179d7752bd4597b1f85b8fbda34745ee11fd\n",
    ),
    // 6. The fragment's distilled copy: 4's correction, the same way.
    (
        "        - **Agents do not cut releases.** ltk blocks `git tag` and release commands.\n          \
         Prepare the version bump and PR; a human (or CI) cuts the tag.\n",
        "        - **Agents do not cut releases.** The project's rules may block release\n          \
         commands such as `git tag`. Prepare the version bump and PR; a human (or\n          \
         CI) cuts the tag.\n",
    ),
    // 7. The task-runner command: the fields a command rule's `match` takes
    // are command, align, args_any, args_all, unless, backgrounded and
    // shells (Go's CommandMatch). `path` is a file-edit rule's, under
    // `path_rules:`, and refused on a command rule.
    (
        "          The allowed rule fields are exactly: `id`, `match` (`command`,\n          \
         `args_any`, `args_all`, `unless`, `shells`, `path`), `action`,\n          \
         `message`, `suggest`, `mode`, `window_seconds`, `delay_seconds`. Do\n          \
         not add anything else.\n",
        "          The allowed rule fields are exactly: `id`, `match` (`command`,\n          \
         `align`, `args_any`, `args_all`, `unless`, `backgrounded`, `shells`),\n          \
         `action`, `message`, `suggest`, `mode`, `window_seconds`,\n          \
         `delay_seconds`. Do not add anything else. (`match.path` is a\n          \
         file-edit rule's, under `path_rules:`, and refused here.)\n",
    ),
];

/// `go` with each pair applied, each `old` found exactly once.
pub fn applied(go: &str, pairs: &[(&str, &str)]) -> String {
    let mut text = go.to_string();
    for (old, new) in pairs {
        let found = text.matches(old).count();
        assert!(
            found == 1,
            "a reviewed change's old text occurs {found} times, not once, in Go's text: \
             Go has changed it, so review the change again: {old:?}"
        );
        text = text.replacen(old, new, 1);
    }
    text
}
