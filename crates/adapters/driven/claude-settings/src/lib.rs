//! Claude Code's side of `manage`: its settings file (`.claude/settings.json`
//! or the user's `~/.claude/settings.json`), the PreToolUse hook merged into
//! it and removed from it as Go ltk 0.7 does, and the bytes written as Go
//! ctxloom's canonical JSON writes them, so the two never rewrite each
//! other's file.

mod canonical;

use std::path::{Path, PathBuf};

use file_system::Fs;
use guard_ports::{Engine, EngineError, Installed, Uninstalled};

/// Claude Code.
#[derive(Copy, Clone, Debug, Default)]
pub struct ClaudeCode;

/// The engine's name, as `--engine` takes it.
pub const NAME: &str = "claude-code";

impl Engine for ClaudeCode {
    fn name(&self) -> &'static str {
        NAME
    }

    fn detect(&self, _fs: &dyn Fs, _dir: &Path) -> bool {
        todo!()
    }

    fn settings_path(
        &self,
        _dir: &Path,
        _global: bool,
        _home: Option<&Path>,
    ) -> Result<PathBuf, EngineError> {
        todo!()
    }

    fn hook_command(&self, _bin: &str, _config: &str) -> String {
        todo!()
    }

    fn install(&self, _settings: &[u8], _command: &str) -> Result<Installed, EngineError> {
        let _ = canonical::canonical(&serde_json::Value::Null);
        todo!()
    }

    fn uninstall(&self, _settings: &[u8], _command: &str) -> Result<Uninstalled, EngineError> {
        todo!()
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
