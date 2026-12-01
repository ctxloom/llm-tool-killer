//! The clock and the environment, from the process.
//!
//! The environment ([`ProcessEnvironment`]) is the process's own variables
//! and the account database's home directories, which the hook inherits
//! from the host that guards a command: what a frontend resolves `$VAR`
//! and `~user` to.

use std::path::Path;

use file_system::Fs;
use guard_ports::{Clock, Environment};

/// The wall clock, in unix seconds as Go's `time.Now().Unix()` counts them.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> i64 {
        match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(since) => i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
            // A clock before the epoch counts back, as Unix() does.
            Err(before) => -i64::try_from(before.duration().as_secs()).unwrap_or(i64::MAX),
        }
    }
}

/// The environment of this process.
pub struct ProcessEnvironment {
    fs: file_system::Os,
}

impl ProcessEnvironment {
    /// The process's variables, and `fs` to read the account database
    /// (`/etc/passwd`) with.
    pub fn new(fs: file_system::Os) -> ProcessEnvironment {
        ProcessEnvironment { fs }
    }
}

impl Environment for ProcessEnvironment {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn home_of(&self, user: &str) -> Option<String> {
        let passwd = self.fs.read_to_string(Path::new("/etc/passwd")).ok()?;
        home_in(&passwd, user)
    }
}

/// The home directory the passwd database `passwd` gives `user`.
pub fn home_in(passwd: &str, user: &str) -> Option<String> {
    passwd.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next() == Some(user))
            .then(|| fields.nth(4).map(str::to_string))
            .flatten()
            .filter(|home| !home.is_empty())
    })
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
