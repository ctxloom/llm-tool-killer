//! The rules source on a filesystem: the nearest config found from the
//! working directory, read and inspected.

use coded_diagnostic::Diagnostic;
use file_system::Fs;
use guard_ports::config::{ConfigSource, Found, Loaded, RulesSource, Unloaded};

use crate::{discover, inspect, read, NoConfig, ReadError};

/// The config of `fs`'s working directory, as [`discover`] finds it.
pub struct FsConfigSource<'a> {
    fs: &'a dyn Fs,
}

impl<'a> FsConfigSource<'a> {
    pub fn new(fs: &'a dyn Fs) -> FsConfigSource<'a> {
        FsConfigSource { fs }
    }
}

impl ConfigSource for FsConfigSource<'_> {
    fn inspect(&self) -> Result<Option<Found>, Box<dyn Diagnostic>> {
        let Some(path) = discover(self.fs) else {
            return Ok(None);
        };
        let shown = path.display().to_string();
        let text = self.fs.read_to_string(&path).map_err(|e| {
            Box::new(ReadError::Unreadable {
                path: shown.clone(),
                detail: e.to_string(),
            }) as Box<dyn Diagnostic>
        })?;
        Ok(Some(Found {
            path: shown,
            inspected: inspect(&text),
        }))
    }
}

impl RulesSource for FsConfigSource<'_> {
    fn load(&self, explicit: Option<&str>) -> Result<Loaded, Unloaded> {
        let path = match explicit.filter(|p| !p.is_empty()) {
            Some(explicit) => std::path::PathBuf::from(explicit),
            None => match discover(self.fs) {
                Some(path) => path,
                None => {
                    return Ok(Loaded {
                        path: None,
                        config: command_rules::Config::empty(),
                        note: Some(Box::new(NoConfig)),
                    })
                }
            },
        };
        match read(self.fs, &path) {
            Ok(config) => Ok(Loaded {
                path: Some(path.display().to_string()),
                config,
                note: None,
            }),
            Err(e @ ReadError::Unreadable { .. }) => Err(Unloaded::Failed(Box::new(e))),
            Err(e @ ReadError::Refused(_)) => Err(Unloaded::Declined(Box::new(e))),
        }
    }
}

#[cfg(test)]
#[path = "source.test.rs"]
mod tests;
