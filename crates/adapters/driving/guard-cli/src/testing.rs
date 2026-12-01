//! What the tests that run commands hand `run`: a wiring over services that
//! find no engine and no rules, for the commands that use none.

use std::path::Path;

use guard_application::Services;
use guard_ports::{RuleCounter, Starters};

use crate::{Schemas, Wiring};

/// A rules counter that counts none.
struct NoRules;

impl RuleCounter for NoRules {
    fn count(&self, _: &str) -> Result<usize, String> {
        Ok(0)
    }
}

/// `use_wiring` given a wiring of `schemas` and inert `manage` services.
pub(crate) fn with_wiring<R>(
    schemas: &dyn Schemas,
    use_wiring: impl FnOnce(&Wiring<'_>) -> R,
) -> R {
    let fs = file_system::Os::new(os::host(), Path::new(env!("CARGO_MANIFEST_DIR")))
        .expect("a working directory");
    let services = Services {
        fs: &fs,
        engines: &[],
        rules: &NoRules,
        starters: Starters {
            defaults: "",
            empty: "",
        },
        home: None,
    };
    use_wiring(&Wiring {
        schemas,
        manage: &services,
    })
}
