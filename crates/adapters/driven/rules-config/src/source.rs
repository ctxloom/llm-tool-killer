//! The rules source on a filesystem: the nearest config found from the
//! working directory, read and inspected.

use coded_diagnostic::Diagnostic;
use file_system::Fs;
use std::path::{Path, PathBuf};

use guard_ports::config::{
    ConfigSource, Found, Generation, Loaded, RulesSource, Unloaded, Upgraded,
};

use crate::{discover, inspect, load, write_upgrades, NoConfig, ReadError};

/// The config of `fs`'s working directory, as [`discover`] finds it.
pub struct FsConfigSource<'a> {
    fs: &'a dyn Fs,
}

impl<'a> FsConfigSource<'a> {
    pub fn new(fs: &'a dyn Fs) -> FsConfigSource<'a> {
        FsConfigSource { fs }
    }
}

impl FsConfigSource<'_> {
    /// `path` as an answer names it: absolute, and canonical where the file
    /// can be resolved, so a relative `--config` is never reported relative.
    fn absolute(&self, path: PathBuf) -> PathBuf {
        self.fs
            .canonicalize(&path)
            .unwrap_or_else(|_| match (path.is_absolute(), self.fs.cwd()) {
                (false, Ok(cwd)) => cwd.join(&path),
                _ => path,
            })
    }

    /// `path`, replaced by its current generation when `upgrade` and it is
    /// an older one that loads: the backup's path when it was.
    fn upgraded(&self, path: &Path, upgrade: bool) -> Result<Option<Upgraded>, ReadError> {
        if !upgrade {
            return Ok(None);
        }
        let loaded = load(self.fs, path)?;
        Ok(match write_upgrades(self.fs, &loaded)? {
            crate::Upgraded::Current => None,
            crate::Upgraded::Written { backup } => Some(Upgraded {
                backup: backup.display().to_string(),
            }),
        })
    }
}

impl ConfigSource for FsConfigSource<'_> {
    fn inspect(
        &self,
        explicit: Option<&str>,
        upgrade: bool,
    ) -> Result<Option<Found>, Box<dyn Diagnostic>> {
        let found = match explicit.filter(|p| !p.is_empty()) {
            Some(explicit) => Some(PathBuf::from(explicit)),
            None => discover(self.fs),
        };
        let Some(path) = found.map(|path| self.absolute(path)) else {
            return Ok(None);
        };
        let shown = path.display().to_string();
        let text = self.fs.read_to_string(&path).map_err(|e| {
            Box::new(ReadError::Unreadable {
                path: shown.clone(),
                detail: e.to_string(),
            }) as Box<dyn Diagnostic>
        })?;
        let inspected = inspect(&text);
        // Only a config that holds no problem is written back.
        let upgraded = if inspected.problems.is_empty() {
            self.upgraded(&path, upgrade)
                .map_err(|e| Box::new(e) as Box<dyn Diagnostic>)?
        } else {
            None
        };
        Ok(Some(Found {
            path: shown,
            upgraded,
            inspected,
        }))
    }
}

impl RulesSource for FsConfigSource<'_> {
    fn load(&self, explicit: Option<&str>, upgrade: bool) -> Result<Loaded, Unloaded> {
        let path = match explicit.filter(|p| !p.is_empty()) {
            Some(explicit) => PathBuf::from(explicit),
            None => match discover(self.fs) {
                Some(path) => path,
                None => {
                    return Ok(Loaded {
                        path: None,
                        config: command_rules::Config::empty(),
                        generation: None,
                        upgraded: None,
                        note: Some(Box::new(NoConfig)),
                    })
                }
            },
        };
        let path = self.absolute(path);
        let failed = |e: ReadError| match e {
            ReadError::Refused(_) => Unloaded::Declined(Box::new(e)),
            _ => Unloaded::Failed(Box::new(e)),
        };
        let loaded = load(self.fs, &path).map_err(failed)?;
        let generation = Generation {
            found: loaded.from(),
            current: crate::CURRENT,
        };
        let config = loaded.config().clone();
        let upgraded = self.upgraded(&path, upgrade).map_err(failed)?;
        Ok(Loaded {
            path: Some(path.display().to_string()),
            config,
            generation: Some(generation),
            upgraded,
            note: None,
        })
    }
}

#[cfg(test)]
#[path = "source.test.rs"]
mod tests;
