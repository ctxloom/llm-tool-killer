//! Claude Code's side of `manage`: its settings file (`.claude/settings.json`
//! or the user's `~/.claude/settings.json`), the PreToolUse hook merged into
//! it and removed from it as Go ltk 0.7 does, and the bytes written as Go
//! ctxloom's canonical JSON writes them, so the two never rewrite each
//! other's file.

mod canonical;
mod json;
mod settings;

use std::path::{Component, Path, PathBuf};

use file_system::{Fs, Kind};
use guard_ports::{Engine, EngineError, HookStatus, Installed, Uninstalled};

/// Claude Code.
#[derive(Copy, Clone, Debug, Default)]
pub struct ClaudeCode;

/// The engine's name, as `--engine` takes it.
pub const NAME: &str = "claude-code";

impl Engine for ClaudeCode {
    fn name(&self) -> &'static str {
        NAME
    }

    fn detect(&self, fs: &dyn Fs, dir: &Path) -> bool {
        fs.metadata(&dir.join(CONFIG_DIR))
            .is_ok_and(|meta| meta.kind == Kind::Dir)
    }

    fn settings_path(
        &self,
        dir: &Path,
        global: bool,
        home: Option<&Path>,
    ) -> Result<PathBuf, EngineError> {
        let base = if global {
            home.ok_or_else(|| EngineError::NoHome {
                ext_err_txt: "$HOME is not defined".to_string(),
            })?
        } else {
            dir
        };
        // As Go's filepath.Join cleans it: no `./` in front, no doubled
        // separator.
        Ok(base
            .join(CONFIG_DIR)
            .join(SETTINGS_FILE)
            .components()
            .filter(|part| !matches!(part, Component::CurDir))
            .collect())
    }

    fn hook_command(&self, bin: &str, config: &str) -> String {
        let mut command = format!("{bin} evaluate");
        if !config.is_empty() {
            command.push_str(" --config ");
            command.push_str(&quoted_if_needed(config));
        }
        command
    }

    fn install(&self, settings: &[u8], command: &str) -> Result<Installed, EngineError> {
        settings::install(settings, command)
    }

    fn uninstall(&self, settings: &[u8], command: &str) -> Result<Uninstalled, EngineError> {
        settings::uninstall(settings, command)
    }

    fn status(&self, settings: &[u8]) -> Result<Option<HookStatus>, EngineError> {
        settings::status(settings)
    }
}

/// Claude Code's configuration directory and its settings file in it.
const CONFIG_DIR: &str = ".claude";
const SETTINGS_FILE: &str = "settings.json";

/// `path` as it can stand on the hook host's command line: unchanged when it
/// is made only of `[A-Za-z0-9._/~-]`, else in double quotes with `\`, `"`,
/// a backtick and `$` escaped, so no path can smuggle shell syntax into the
/// hook command (and `$HOME` is not expanded).
fn quoted_if_needed(path: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '/' | '~' | '-');
    if !path.is_empty() && path.chars().all(safe) {
        return path.to_string();
    }
    let mut quoted = String::from("\"");
    for c in path.chars() {
        if matches!(c, '\\' | '"' | '`' | '$') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
