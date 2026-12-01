//! An engine's side of `manage`: where its hook settings live, the command
//! its hook runs, and the merge and the removal of the hook in them.

use std::path::{Path, PathBuf};

use file_system::Fs;

use crate::EngineError;

/// A hook installed: the settings to write, and the matcher it upgraded in
/// place, if an older one was there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Installed {
    pub settings: Vec<u8>,
    pub upgraded: Option<MatcherUpgrade>,
}

/// An installed hook found under an older matcher, and the one it is now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MatcherUpgrade {
    pub old: String,
    pub new: String,
}

/// A hook removed, or not found: the settings as they would be written, and
/// whether a hook was dropped (when not, the file is not rewritten).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Uninstalled {
    pub settings: Vec<u8>,
    pub removed: bool,
}

/// An LLM agent whose pre-tool hook `manage` installs.
pub trait Engine {
    /// The name `--engine` takes, exactly.
    fn name(&self) -> &'static str;

    /// Whether the project at `dir` uses this engine.
    fn detect(&self, fs: &dyn Fs, dir: &Path) -> bool;

    /// The engine's hook settings file: the project's under `dir`, or the
    /// user's under `home` when `global`.
    ///
    /// # Errors
    /// [`EngineError::NoHome`] when `global` and no home is known.
    fn settings_path(
        &self,
        dir: &Path,
        global: bool,
        home: Option<&Path>,
    ) -> Result<PathBuf, EngineError>;

    /// The command line the hook runs: `bin` evaluating with the rules file
    /// `config` (none when empty).
    fn hook_command(&self, bin: &str, config: &str) -> String;

    /// `settings` (the file's bytes, empty when there is none) with the hook
    /// running `command` merged in, written as the engine's own writers
    /// write it.
    ///
    /// # Errors
    /// The settings are not a document this can merge into.
    fn install(&self, settings: &[u8], command: &str) -> Result<Installed, EngineError>;

    /// `settings` without the hook running `command`.
    ///
    /// # Errors
    /// The settings are not a document this can read.
    fn uninstall(&self, settings: &[u8], command: &str) -> Result<Uninstalled, EngineError>;
}
