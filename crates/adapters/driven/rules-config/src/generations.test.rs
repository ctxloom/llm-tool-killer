//! The registry of generations holds together: one chain from the oldest to
//! the current, each generation's type loaded by the layout.

use super::{layout, registry};
use crate::{CURRENT, OLDEST};

#[test]
fn test_the_registry_is_one_chain_from_the_oldest_generation_to_the_current() {
    let registry = registry();
    assert_eq!((registry.oldest(), registry.current()), (OLDEST, CURRENT));
    assert!(registry.readable(OLDEST).is_ok());
    assert!(registry.readable(CURRENT).is_ok());
    assert!(registry.readable(CURRENT + 1).is_err());
}

#[test]
fn test_the_layout_reads_every_generation_the_registry_does() {
    let layout = layout();
    let fs = file_system::Os::new(os::host(), std::path::Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("the crate dir");
    for (text, generation) in [
        ("rules: []\n", 0),
        ("version: 1\n", 0),
        ("schema_version: 0\n", 0),
        ("schema_version: 1\n", 1),
        ("schema_version: 2\n", 2),
    ] {
        assert_eq!(
            layout
                .detect(&fs, std::path::Path::new("c.yaml"), text)
                .ok(),
            Some(generation),
            "{text:?}"
        );
    }
}
