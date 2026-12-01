//! The guard's ports: the hook installer's (an engine's settings, found,
//! merged and pruned), the rules the shipped starters hold, and the starters
//! themselves. The other ports (frontends, the rules source, submodules, the
//! confirm store, the clock, the environment) come with their slices.

mod engine;
mod error;

pub use engine::{Engine, HookSource, HookStatus, Installed, MatcherUpgrade, Uninstalled};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{EngineError, EN_US};

/// The rules file a fresh install writes: the shipped defaults, or an empty
/// config for the user to fill in.
#[derive(Copy, Clone, Debug)]
pub struct Starters<'a> {
    pub defaults: &'a str,
    pub empty: &'a str,
}

/// How many rules a rules file holds, as the rule language reads it: a
/// document that is no rules file is an error, its account the reason.
pub trait RuleCounter {
    fn count(&self, text: &str) -> Result<usize, String>;
}
