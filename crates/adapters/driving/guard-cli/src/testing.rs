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

/// `use_wiring` given a wiring of `schemas` and inert `manage` services,
/// no config found.
pub(crate) fn with_wiring<R>(
    schemas: &dyn Schemas,
    use_wiring: impl FnOnce(&Wiring<'_>) -> R,
) -> R {
    with_config(&crate::config::NoConfig, schemas, use_wiring)
}

/// As [`with_wiring`], the config verbs inspecting `config`.
pub(crate) fn with_config<R>(
    config: &dyn guard_ports::config::ConfigSource,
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
    use_wiring(&Wiring::reading(config, schemas, &services))
}
