//! `manage install` and `manage uninstall`: the hook put into, and taken out
//! of, an engine's settings, and the rules file a fresh install scaffolds.
//!
//! Each reports on the way through a notifier (what Go ltk says on stderr,
//! in its order), and a refusal ends it: what was said before it stays said.
//! `--print` is a dry run: it writes nothing, the scaffold included.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use file_system::{Fs, Perms};
use guard_ports::{Engine, RuleCounter, Starters};
use os::Mode;

use crate::{ManageError, Notice};

/// Which settings file: the project's, or the user's.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    Project,
    Global,
}

/// Whether to write, or only show what would be written.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Write {
    Apply,
    Preview,
}

/// What a fresh rules file holds.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Starter {
    Defaults,
    Empty,
}

/// What to do with a rules file that is already there.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Existing {
    Keep,
    Replace,
}

/// What `manage install` and `manage uninstall` are asked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    /// The engine by name, or none to detect it.
    pub engine: Option<String>,
    /// The settings file, or none for the engine's own.
    pub settings: Option<PathBuf>,
    /// The ltk invocation the hook runs.
    pub bin: String,
    /// The rules file the hook uses; empty for none.
    pub config: String,
    pub scope: Scope,
    pub write: Write,
    pub starter: Starter,
    pub existing: Existing,
}

/// What `manage` works through.
pub struct Services<'a> {
    pub fs: &'a dyn Fs,
    pub engines: &'a [&'a dyn Engine],
    pub rules: &'a dyn RuleCounter,
    pub starters: Starters<'a>,
    /// The user's home directory, if known.
    pub home: Option<&'a Path>,
}

/// A use case: [`install`] or [`uninstall`].
pub type Action =
    fn(&Services<'_>, &Request, &mut dyn FnMut(Notice)) -> Result<Option<Vec<u8>>, ManageError>;

/// Add the hook to the engine's settings, scaffolding the rules file first.
/// What it says on the way goes to `notify`; with [`Write::Preview`] the
/// settings that would be written are returned and nothing is.
///
/// # Errors
/// What stops it, after what it said before.
pub fn install(
    services: &Services<'_>,
    request: &Request,
    notify: &mut dyn FnMut(Notice),
) -> Result<Option<Vec<u8>>, ManageError> {
    let (engine, path) = resolve(services, request)?;
    let rules_path = hook_rules_path(request);
    if rules_path != request.config {
        notify(Notice::GlobalDropsConfig {
            config: request.config.clone(),
        });
    }
    let command = engine.hook_command(&request.bin, rules_path);
    // `--print` is a dry run: the merged settings are shown without touching
    // the filesystem, so no scaffold either.
    if !request.config.is_empty() && request.write == Write::Apply {
        scaffold(services, request, notify)?;
    }
    let existing = read_if_exists(services.fs, &path)?;
    let installed = engine.install(&existing.unwrap_or_default(), &command)?;
    if let Some(upgrade) = installed.upgraded {
        notify(Notice::MatcherUpgraded {
            old: upgrade.old,
            new: upgrade.new,
        });
    }
    if request.write == Write::Preview {
        return Ok(Some(installed.settings));
    }
    write_file(services.fs, &path, &installed.settings)?;
    notify(Notice::Installed {
        engine: engine.name().to_string(),
        settings: path.display().to_string(),
        command,
    });
    Ok(None)
}

/// Remove the hook from the engine's settings; nothing found rewrites
/// nothing. With [`Write::Preview`] the settings that would be written are
/// returned.
///
/// # Errors
/// As [`install`].
pub fn uninstall(
    services: &Services<'_>,
    request: &Request,
    notify: &mut dyn FnMut(Notice),
) -> Result<Option<Vec<u8>>, ManageError> {
    let (engine, path) = resolve(services, request)?;
    let command = engine.hook_command(&request.bin, hook_rules_path(request));
    let Some(existing) = read_if_exists(services.fs, &path)? else {
        notify(Notice::NothingToUninstall {
            path: path.display().to_string(),
        });
        return Ok(None);
    };
    let uninstalled = engine.uninstall(&existing, &command)?;
    if request.write == Write::Preview {
        return Ok(Some(uninstalled.settings));
    }
    // No matching hook (installed under other --bin or --config): the user's
    // settings are not re-serialized for a removal that did not happen.
    if !uninstalled.removed {
        notify(Notice::NoMatchingHook {
            path: path.display().to_string(),
        });
        return Ok(None);
    }
    write_file(services.fs, &path, &uninstalled.settings)?;
    notify(Notice::Removed {
        engine: engine.name().to_string(),
        path: path.display().to_string(),
    });
    Ok(None)
}

/// The engine and the settings file the request names: `--bin` must name a
/// program (an empty one builds a hook that can never run, which Claude Code
/// treats as an allow), the engine is named exactly or detected, and the
/// settings are `--settings` or the engine's own.
fn resolve<'a>(
    services: &Services<'a>,
    request: &Request,
) -> Result<(&'a dyn Engine, PathBuf), ManageError> {
    if request.bin.trim().is_empty() {
        return Err(ManageError::BinBlank);
    }
    let engine = match &request.engine {
        Some(name) => services
            .engines
            .iter()
            .copied()
            .find(|engine| engine.name() == name)
            .ok_or_else(|| ManageError::UnknownEngine { name: name.clone() })?,
        None => services
            .engines
            .iter()
            .copied()
            .find(|engine| engine.detect(services.fs, Path::new(".")))
            .ok_or(ManageError::NoEngineDetected)?,
    };
    let path = match &request.settings {
        Some(path) => path.clone(),
        None => engine.settings_path(
            Path::new("."),
            request.scope == Scope::Global,
            services.home,
        )?,
    };
    Ok((engine, path))
}

/// The rules path baked into the hook command. A user-level install is
/// consulted in every project, and the hook runs with the project as its
/// working directory, so a relative path would resolve somewhere different in
/// each, and deny everything where the file is not: it is left out, and
/// evaluate finds each project's own rules. An absolute path names one
/// machine-wide file, and stays. Install and uninstall both ask, so uninstall
/// matches the command install wrote.
fn hook_rules_path(request: &Request) -> &str {
    if request.scope == Scope::Global
        && !request.config.is_empty()
        && !Path::new(&request.config).is_absolute()
    {
        ""
    } else {
        &request.config
    }
}

/// Write the starter rules file to `request.config`. An existing file is not
/// replaced unless asked, and then after a backup to `<path>.bak` in its own
/// mode. The starter is checked first, before anything is touched.
fn scaffold(
    services: &Services<'_>,
    request: &Request,
    notify: &mut dyn FnMut(Notice),
) -> Result<(), ManageError> {
    let fs = services.fs;
    let path = Path::new(&request.config);
    let shown = request.config.clone();
    let content = match request.starter {
        Starter::Empty => services.starters.empty,
        Starter::Defaults => {
            // A rule-less file is a valid allow-all config: writing one would
            // install a guard that gates nothing and report success.
            let count = services
                .rules
                .count(services.starters.defaults)
                .map_err(|ext_err_txt| ManageError::DefaultsUnparseable { ext_err_txt })?;
            if count == 0 {
                return Err(ManageError::DefaultsEmpty { path: shown });
            }
            services.starters.defaults
        }
    };
    match fs.metadata(path) {
        Ok(meta) => {
            if request.existing == Existing::Keep {
                notify(Notice::RulesKept { path: shown });
                return Ok(());
            }
            let backup = format!("{shown}.bak");
            let failed = |e: std::io::Error| ManageError::BackupFailed {
                path: shown.clone(),
                ext_err_txt: e.to_string(),
            };
            let bytes = fs.read(path).map_err(failed)?;
            // The backup is a copy of the user's file: it keeps its mode,
            // and an empty one is copied empty.
            let mode = meta.mode.unwrap_or(Mode::PRIVATE_FILE);
            fs.write_atomic(Path::new(&backup), &bytes, Perms::Exact(mode))
                .map_err(failed)?;
            notify(Notice::RulesBackedUp { backup });
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        // Neither there nor not there: a path component that is a file, an
        // unreadable parent.
        Err(e) => {
            return Err(ManageError::CheckRulesFile {
                ext_err_txt: e.to_string(),
            })
        }
    }
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs.create_dir_all(parent, Mode::DIR)
            .map_err(|e| ManageError::MakeDirectory {
                path: parent.display().to_string(),
                ext_err_txt: e.to_string(),
            })?;
    }
    fs.write_atomic(path, content.as_bytes(), Perms::Exact(Mode::FILE))
        .map_err(|e| ManageError::WriteRules {
            path: shown.clone(),
            ext_err_txt: e.to_string(),
        })?;
    notify(Notice::RulesWritten { path: shown });
    Ok(())
}

/// The file's bytes, or none when it is not there.
fn read_if_exists(fs: &dyn Fs, path: &Path) -> Result<Option<Vec<u8>>, ManageError> {
    match fs.read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(ManageError::ReadSettings {
            path: path.display().to_string(),
            ext_err_txt: e.to_string(),
        }),
    }
}

/// Write `data` over `path` atomically (a sibling temporary file, renamed
/// into place, so an interrupt leaves no truncated settings), its directory
/// made, the file's own mode kept. A file with nothing in it is never
/// written: these files hold the user's other settings too.
fn write_file(fs: &dyn Fs, path: &Path, data: &[u8]) -> Result<(), ManageError> {
    let shown = path.display().to_string();
    if data.is_empty() {
        return Err(ManageError::EmptySettings { path: shown });
    }
    let failed = |e: std::io::Error| ManageError::WriteSettings {
        path: shown.clone(),
        ext_err_txt: e.to_string(),
    };
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        fs.create_dir_all(dir, Mode::DIR).map_err(failed)?;
    }
    fs.write_atomic(path, data, Perms::KeepOr(Mode::FILE))
        .map_err(failed)
}

#[cfg(test)]
#[path = "manage.test.rs"]
mod tests;
