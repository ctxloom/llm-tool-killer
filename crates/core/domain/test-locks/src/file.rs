//! The lock record: `.ltk/locks.yaml`, written by `ltk lock` and
//! `ltk unlock`, one entry per locked file.

use serde::Deserialize;

use crate::{hash, Finding, LOCK_FILE};

/// The rules files `ltk` reads; once a project holds a lock they are as
/// closed to an agent as the record, or an edit could switch the guard off.
const CONFIG_FILES: [&str; 2] = [".ltk/config.yaml", ".ltk.yaml"];

/// The record's format generation.
const SCHEMA_VERSION: u32 = 1;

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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(default)]
    schema_version: Option<u32>,
    #[serde(default)]
    locks: Vec<EntryDocument>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EntryDocument {
    path: String,
    hash: String,
    commit: String,
}

/// `text` as a YAML double-quoted scalar (JSON's strings are YAML's).
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| String::from("\"\""))
}

impl LockFile {
    /// The record `text` holds.
    ///
    /// # Errors
    /// `text` is not a lock record.
    pub fn parse(text: &str) -> Result<LockFile, Finding> {
        let invalid = |detail: String| Finding::FileInvalid { detail };
        let document =
            serde_saphyr::from_str::<Option<Document>>(text).map_err(|e| invalid(e.to_string()))?;
        let Some(document) = document else {
            return Ok(LockFile::default());
        };
        if let Some(found) = document.schema_version.filter(|v| *v != SCHEMA_VERSION) {
            return Err(invalid(format!("schema_version {found} is not read here")));
        }
        let mut file = LockFile::default();
        for entry in document.locks {
            file.lock(Entry {
                path: entry.path,
                hash: entry.hash,
                commit: entry.commit,
            });
        }
        Ok(file)
    }

    /// The record as the file holds it.
    pub fn render(&self) -> String {
        let mut out = format!(
            "# Written by `ltk lock` and `ltk unlock`; edit it with them.\nschema_version: {SCHEMA_VERSION}\n"
        );
        if self.entries.is_empty() {
            out.push_str("locks: []\n");
            return out;
        }
        out.push_str("locks:\n");
        for entry in &self.entries {
            out.push_str(&format!(
                "  - path: {}\n    hash: {}\n    commit: {}\n",
                quoted(&entry.path),
                quoted(&entry.hash),
                quoted(&entry.commit)
            ));
        }
        out
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn find(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.path == path)
    }

    /// The refusal an edit of `path` (relative to the project's root) meets,
    /// if it meets one, worded for `program`.
    pub fn refuses(&self, path: &str, program: &str) -> Option<Finding> {
        if path == LOCK_FILE {
            return Some(Finding::RecordProtected {
                path: path.to_string(),
                program: program.to_string(),
            });
        }
        if let Some(entry) = self.find(path) {
            return Some(Finding::Locked {
                path: entry.path.clone(),
                commit: entry.commit.clone(),
                program: program.to_string(),
            });
        }
        (!self.entries.is_empty() && CONFIG_FILES.contains(&path)).then(|| {
            Finding::ConfigProtected {
                path: path.to_string(),
            }
        })
    }

    /// Every locked file whose content `read` does not give as recorded, in
    /// path order.
    pub fn drift(&self, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Vec<Finding> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let path = entry.path.clone();
                match read(&entry.path) {
                    None => Some(Finding::Missing { path }),
                    Some(content) if hash(&content) != entry.hash => {
                        Some(Finding::Changed { path })
                    }
                    Some(_) => None,
                }
            })
            .collect()
    }

    /// Records `entry`, replacing the one for its path.
    pub fn lock(&mut self, entry: Entry) {
        self.entries.retain(|e| e.path != entry.path);
        self.entries.push(entry);
        self.entries.sort_by(|a, b| a.path.cmp(&b.path));
    }

    /// Drops the entry for `path`; whether there was one.
    pub fn unlock(&mut self, path: &str) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.path != path);
        self.entries.len() != before
    }
}
