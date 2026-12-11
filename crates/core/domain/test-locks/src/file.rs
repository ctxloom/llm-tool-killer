//! The lock record: `.ltk/locks.yaml`, written by `ltk lock` and
//! `ltk unlock`, one entry per locked file.

use crate::Finding;

/// One locked file: where it is, the hash of what was reviewed, and the
/// commit that was approved (a record; never matched on).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub path: String,
    pub hash: String,
    pub commit: String,
}

/// The lock record, entries ordered by path.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LockFile {
    entries: Vec<Entry>,
}

impl LockFile {
    /// The record `text` holds.
    ///
    /// # Errors
    /// `text` is not a lock record.
    pub fn parse(_text: &str) -> Result<LockFile, Finding> {
        Ok(LockFile::default())
    }

    /// The record as the file holds it.
    pub fn render(&self) -> String {
        String::new()
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn find(&self, _path: &str) -> Option<&Entry> {
        None
    }

    /// The refusal an edit of `path` (relative to the project's root) meets,
    /// if it meets one, worded for `program`.
    pub fn refuses(&self, _path: &str, _program: &str) -> Option<Finding> {
        None
    }

    /// Every locked file whose content `read` does not give as recorded, in
    /// path order.
    pub fn drift(&self, _read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<Finding> {
        Vec::new()
    }

    /// Records `entry`, replacing the one for its path.
    pub fn lock(&mut self, _entry: Entry) {}

    /// Drops the entry for `path`; whether there was one.
    pub fn unlock(&mut self, _path: &str) -> bool {
        false
    }
}
