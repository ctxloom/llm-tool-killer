//! `manage status`: what each engine's settings hold for ltk's hook, in the
//! project and in the user's own, as `manage install` would write it. It
//! reads and writes nothing: no file is made, not a directory, not a lock.

use serde::Serialize;

use crate::Services;

/// The answer's format generation.
pub const FORMAT: u32 = 1;

/// Which settings file of an engine.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileScope {
    /// The project's.
    Project,
    /// The user's own.
    User,
}

/// What one settings file holds for ltk's hook.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct EngineStatus {
    pub engine: String,
    /// Where the file is (or would be), as `manage` names it.
    pub file: String,
    pub scope: FileScope,
    pub installed: bool,
    /// The command the hook runs; none when it is not installed.
    pub command: Option<String>,
    /// Whether its matcher is the one install writes now; none when it is
    /// not installed.
    pub matcher_current: Option<bool>,
    /// `ltk` when it is written the way `manage install` writes it, `other`
    /// when it is not; none when it is not installed.
    pub source: Option<&'static str>,
    /// Why the file could not be read, when it could not: the hook is then
    /// reported as not installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The answer of `manage status`.
#[derive(Clone, PartialEq, Eq, Debug, Serialize)]
pub struct Status {
    pub format: u32,
    pub engines: Vec<EngineStatus>,
}

/// What every engine's settings, the project's and then the user's, hold.
pub fn status(_services: &Services<'_>) -> Status {
    todo!()
}

#[cfg(test)]
#[path = "status.test.rs"]
mod tests;
