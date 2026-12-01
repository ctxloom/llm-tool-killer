//! `manage status`: what each engine's settings hold for ltk's hook, in the
//! project and in the user's own, as `manage install` would write it. It
//! reads and writes nothing: no file is made, not a directory, not a lock.

use std::io::ErrorKind;
use std::path::Path;

use coded_diagnostic::Diagnostic;
use guard_ports::{Engine, HookSource, HookStatus};
use serde::Serialize;

use crate::{ManageError, Services};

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

/// What every engine's settings, the project's and then the user's, hold;
/// `say` words an engine's or a file's refusal, which is reported beside the
/// file rather than stopping the rest. The user's file of an engine is left
/// out when no home is known.
pub fn status(services: &Services<'_>, say: &dyn Fn(&dyn Diagnostic) -> String) -> Status {
    let mut engines = Vec::new();
    for engine in services.engines.iter().copied() {
        for (scope, global) in [(FileScope::Project, false), (FileScope::User, true)] {
            let Ok(path) = engine.settings_path(Path::new("."), global, services.home) else {
                continue;
            };
            let mut report = EngineStatus {
                engine: engine.name().to_string(),
                file: path.display().to_string(),
                scope,
                installed: false,
                command: None,
                matcher_current: None,
                source: None,
                error: None,
            };
            match hook_in(services, engine, &path) {
                Ok(Some(hook)) => {
                    report.installed = true;
                    report.command = Some(hook.command);
                    report.matcher_current = Some(hook.matcher_current);
                    report.source = Some(match hook.source {
                        HookSource::Ltk => "ltk",
                        HookSource::Other => "other",
                    });
                }
                Ok(None) => {}
                Err(why) => report.error = Some(say(&*why)),
            }
            engines.push(report);
        }
    }
    Status {
        format: FORMAT,
        engines,
    }
}

/// The hook `engine`'s settings at `path` hold, none when there is no file.
fn hook_in(
    services: &Services<'_>,
    engine: &dyn Engine,
    path: &Path,
) -> Result<Option<HookStatus>, Box<dyn Diagnostic>> {
    let bytes = match services.fs.read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(Box::new(ManageError::ReadSettings {
                path: path.display().to_string(),
                ext_err_txt: e.to_string(),
            }))
        }
    };
    engine
        .status(&bytes)
        .map_err(|e| Box::new(e) as Box<dyn Diagnostic>)
}

#[cfg(test)]
#[path = "status.test.rs"]
mod tests;
