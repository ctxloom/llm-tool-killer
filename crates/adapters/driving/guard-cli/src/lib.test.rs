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
