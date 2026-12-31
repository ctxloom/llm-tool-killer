//! The test lock's verbs: `lock`, `unlock` and `locks check`, over the lock
//! book. They all work in the project the working directory belongs to:
//! where the rules file is, else where a lock record is.

use guard_ports::config::{RulesSource, Unloaded};
use guard_ports::{Located, LockBook};
use test_locks::{check_lockable, hash, relative, Entry, Finding};

use crate::Refused;

/// What `lock` was asked.
#[derive(Copy, Clone, Debug)]
pub struct LockRequest<'a> {
    /// The files to lock, as the command line wrote them.
    pub paths: &'a [String],
    /// The commit to record (HEAD when none): with no `paths`, the commit
    /// whose test files are locked.
    pub commit: Option<&'a str>,
    /// `--config`.
    pub config: Option<&'a str>,
}

/// What `lock` did.
#[derive(Debug)]
pub struct Locked {
    /// The entries now in the record for what was asked.
    pub locked: Vec<Entry>,
    /// What a commit changed that no lock may hold, each with its reason:
    /// reported, not locked.
    pub skipped: Vec<Finding>,
}

/// What `locks check` found.
#[derive(Debug)]
pub struct Checked {
    /// How many files are locked.
    pub locks: usize,
    /// Every locked file whose content is not what was locked.
    pub drift: Vec<Finding>,
}

fn declined(finding: Finding) -> Refused {
    Refused::Declined(Box::new(finding))
}

/// The project the verbs work in.
fn project(
    book: &dyn LockBook,
    rules: &dyn RulesSource,
    config: Option<&str>,
) -> Result<Located, Refused> {
    let loaded = rules.load(config, false).map_err(|why| match why {
        Unloaded::Failed(why) => Refused::Failed(why),
        Unloaded::Declined(why) => Refused::Declined(why),
    })?;
    book.locate(loaded.path.as_deref())
        .ok_or_else(|| declined(Finding::NoProject))
}

/// `path` as the command line wrote it, relative to the project's root.
fn in_project(located: &Located, path: &str) -> Result<String, Refused> {
    relative(&located.root, &located.cwd, path).ok_or_else(|| {
        declined(Finding::OutsideProject {
            path: path.to_string(),
        })
    })
}

/// The entry that locks `path` at what it holds now.
fn entry_of(
    book: &dyn LockBook,
    root: &str,
    path: &str,
    commit: &str,
) -> Result<Result<Entry, Finding>, Refused> {
    let content = book
        .content(root, path)
        .map_err(Refused::Failed)?
        .ok_or_else(|| Finding::NoSuchFile {
            path: path.to_string(),
        });
    Ok(content.and_then(|content| {
        check_lockable(path, &content)?;
        Ok(Entry {
            path: path.to_string(),
            hash: hash(&content),
            commit: commit.to_string(),
        })
    }))
}

/// Locks the named files, or the test files of the commit named, at what
/// they hold now.
///
/// # Errors
/// A named file cannot be locked (nothing is then recorded), or the record
/// cannot be read or written.
pub fn lock(
    book: &dyn LockBook,
    rules: &dyn RulesSource,
    request: LockRequest<'_>,
) -> Result<Locked, Refused> {
    let located = project(book, rules, request.config)?;
    let root = &located.root;
    if request.paths.is_empty() && request.commit.is_none() {
        return Err(declined(Finding::NothingToLock));
    }
    let commit = book.commit(root, request.commit).map_err(Refused::Failed)?;
    let (named, from_commit) = match (request.paths, request.commit) {
        ([], Some(rev)) => (book.changed_in(root, rev).map_err(Refused::Failed)?, true),
        (paths, _) => (
            paths
                .iter()
                .map(|path| in_project(&located, path))
                .collect::<Result<_, _>>()?,
            false,
        ),
    };
    let mut record = book.read(root).map_err(Refused::Failed)?;
    let mut done = Locked {
        locked: Vec::new(),
        skipped: Vec::new(),
    };
    for path in &named {
        match entry_of(book, root, path, &commit)? {
            Ok(entry) => done.locked.push(entry),
            Err(finding) if from_commit => done.skipped.push(finding),
            Err(finding) => return Err(declined(finding)),
        }
    }
    for entry in &done.locked {
        record.lock(entry.clone());
    }
    book.write(root, &record).map_err(Refused::Failed)?;
    Ok(done)
}

/// Removes the locks of the named files.
///
/// # Errors
/// A named file is not locked (nothing is then removed), or the record
/// cannot be read or written.
pub fn unlock(
    book: &dyn LockBook,
    rules: &dyn RulesSource,
    paths: &[String],
    config: Option<&str>,
) -> Result<Vec<String>, Refused> {
    let located = project(book, rules, config)?;
    let mut record = book.read(&located.root).map_err(Refused::Failed)?;
    let named = paths
        .iter()
        .map(|path| in_project(&located, path))
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(path) = named.iter().find(|path| record.find(path).is_none()) {
        return Err(declined(Finding::NotLocked { path: path.clone() }));
    }
    for path in &named {
        record.unlock(path);
    }
    book.write(&located.root, &record)
        .map_err(Refused::Failed)?;
    Ok(named)
}

/// Whether every locked file still holds what was locked.
///
/// # Errors
/// The record cannot be read.
pub fn check_locks(
    book: &dyn LockBook,
    rules: &dyn RulesSource,
    config: Option<&str>,
) -> Result<Checked, Refused> {
    let located = project(book, rules, config)?;
    let record = book.read(&located.root).map_err(Refused::Failed)?;
    let read = |path: &str| book.content(&located.root, path).ok().flatten();
    Ok(Checked {
        locks: record.entries().len(),
        drift: record.drift(&read),
    })
}
