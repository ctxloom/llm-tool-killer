//! The real interpreter: `pwsh` (preferred) or `powershell`, found on the
//! PATH it is given through the file-system seam, run under a deadline with
//! its whole process tree killed when it passes, the command line travelling
//! in `LTK_SRC` and never on argv, parsed and never executed.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use file_system::Fs;
use run_within::{run_within, Spec, Within};

use crate::error::PwshError;
use crate::script::PARSE_SCRIPT;
use crate::Runner;

/// How long one run of the interpreter may take.
pub const PARSE_TIMEOUT: Duration = Duration::from_secs(5);

/// The interpreters, in order of preference.
const PROGRAMS: [&str; 2] = ["pwsh", "powershell"];

/// Runs the parse script in the real interpreter.
///
/// The interpreter is looked up once, by this runner: a lookup owned by the
/// process would freeze its first answer, "not found" included, with no
/// owner able to invalidate it.
pub struct ProcessRunner {
    fs: Box<dyn Fs>,
    /// The environment the interpreter is given, whole: the hook's own.
    env: Vec<(OsString, OsString)>,
    deadline: Duration,
    interpreter: OnceLock<Option<PathBuf>>,
}

impl ProcessRunner {
    /// A runner over `fs`, giving the interpreter `env` and looking it up
    /// on `env`'s `PATH` (and `PATHEXT`, on Windows).
    pub fn new(fs: Box<dyn Fs>, env: Vec<(OsString, OsString)>) -> ProcessRunner {
        ProcessRunner {
            fs,
            env,
            deadline: PARSE_TIMEOUT,
            interpreter: OnceLock::new(),
        }
    }

    /// The same runner under another deadline.
    pub fn within(mut self, deadline: Duration) -> ProcessRunner {
        self.deadline = deadline;
        self
    }

    fn var(&self, name: &str) -> Option<String> {
        let key = self.fs.os().flavor().env_key(name);
        self.env
            .iter()
            .find(|(k, _)| self.fs.os().flavor().env_key(&k.to_string_lossy()) == key)
            .map(|(_, v)| v.to_string_lossy().into_owned())
    }

    fn find(&self) -> Option<PathBuf> {
        let flavor = self.fs.os().flavor();
        let path = self.var("PATH")?;
        let pathext = self.var("PATHEXT");
        let dirs = flavor.split_search_path(&path);
        for program in PROGRAMS {
            for dir in &dirs {
                for candidate in flavor.candidates(program, pathext.as_deref()) {
                    let file = PathBuf::from(dir).join(candidate);
                    if self
                        .fs
                        .metadata(&file)
                        .is_ok_and(|meta| meta.kind == file_system::Kind::File && meta.executable)
                    {
                        return Some(file);
                    }
                }
            }
        }
        None
    }
}

impl Runner for ProcessRunner {
    fn run(&self, source: &str) -> Result<Vec<u8>, PwshError> {
        let interpreter = self
            .interpreter
            .get_or_init(|| self.find())
            .as_ref()
            .ok_or(PwshError::Unavailable)?;
        let spec = Spec::new(interpreter)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-NoLogo",
                "-Command",
                PARSE_SCRIPT,
            ])
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .envs([("LTK_SRC", source)]);
        let outcome =
            run_within(&spec, &Within::new(self.deadline)).map_err(|e| PwshError::RunFailed {
                detail: e.to_string(),
                stderr: String::new(),
            })?;
        if outcome.timed_out {
            return Err(PwshError::TimedOut {
                deadline: format!("{:?}", self.deadline),
            });
        }
        match outcome.status {
            Some(status) if status.success() => Ok(outcome.stdout),
            status => Err(PwshError::RunFailed {
                detail: status.map_or_else(|| "no exit status".to_string(), |s| s.to_string()),
                stderr: String::from_utf8_lossy(&outcome.stderr).trim().to_string(),
            }),
        }
    }
}

#[cfg(test)]
#[path = "process.test.rs"]
mod tests;
