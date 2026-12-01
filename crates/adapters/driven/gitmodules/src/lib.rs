//! .gitmodules found ([`submodule_paths`]) and read ([`parse`]), for the
//! `@submodules` path rules, as Go ltk 0.7's `scm` package finds and reads
//! it.
//!
//! - **Finding:** the start directory, then each ancestor, each tried for
//!   a `.gitmodules`; the walk stops at the first directory whose `.git`
//!   git itself would take as a working tree's root: a directory, or a
//!   gitfile (`gitdir: ...`, a submodule's or a linked worktree's). A
//!   parent repository's `.gitmodules` names the parent's submodules, by
//!   paths relative to it, so it is never read from inside an inner tree.
//!   (The config search is looser, stopping only at a `.git` directory,
//!   so a superproject's rules reach into its submodules; its submodule
//!   paths must not.)
//! - **Failing loud:** "there are no submodules" and "I could not find
//!   out" are different answers. A `.gitmodules` that exists and cannot be
//!   read, a `.git` that cannot be looked at, a `.git` that is neither a
//!   directory nor a gitfile, and an empty start directory are each an
//!   error, never the empty answer that leaves an `@submodules` rule
//!   guarding nothing.
//! - **Reading:** git-config's own reading of `submodule.<name>.path`: a
//!   `path` key counts only inside a `[submodule ...]` section (names
//!   case-insensitive, quoted or dotted subsections, a key on the header's
//!   own line); its value with `;` and `#` comments, `"` quoting and `\`
//!   escapes decoded.

use std::io;
use std::path::{Component, Path, PathBuf};

use file_system::{Fs, Kind};

mod error;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{LookupError, EN_US};

/// The submodule paths the nearest `.gitmodules` at or above `start`
/// declares, as written; empty when there is none, or it declares none.
pub fn submodule_paths(fs: &dyn Fs, start: &Path) -> Result<Vec<String>, LookupError> {
    // An empty start is a caller that does not know where it is: cleaned,
    // it would be `.`, whose walk ends at once with "no submodules", the
    // one answer never to invent.
    if start.to_string_lossy().trim().is_empty() {
        return Err(LookupError::NoStart);
    }
    let mut dir = clean(start);
    loop {
        let modules = dir.join(".gitmodules");
        match fs.read(&modules) {
            Ok(bytes) => return Ok(parse(&String::from_utf8_lossy(&bytes))),
            // Not here: the one failure that says anything of submodules.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => {
                return Err(LookupError::Unreadable {
                    path: modules.display().to_string(),
                    detail: e.to_string(),
                    cause: e.kind(),
                })
            }
        }
        if is_repository_root(fs, &dir)? {
            return Ok(Vec::new());
        }
        match dir.parent() {
            Some(parent) => dir = parent.to_path_buf(),
            // The top (or a relative start's working directory), without
            // finding one.
            None => return Ok(Vec::new()),
        }
    }
}

/// Whether `dir` is a working tree's root: its `.git` is a directory, or
/// a gitfile pointer (`gitdir: ...`). A `.git` that is neither is a broken
/// repository by git's own rules, and one that cannot be looked at is no
/// evidence of absence: both are errors, not guesses.
fn is_repository_root(fs: &dyn Fs, dir: &Path) -> Result<bool, LookupError> {
    let git = dir.join(".git");
    let shown = || git.display().to_string();
    let meta = match fs.metadata(&git) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(LookupError::Unstatable {
                path: shown(),
                detail: e.to_string(),
                cause: e.kind(),
            })
        }
    };
    if meta.kind == Kind::Dir {
        return Ok(true);
    }
    let bytes = fs.read(&git).map_err(|e| LookupError::GitUnreadable {
        path: shown(),
        detail: e.to_string(),
        cause: e.kind(),
    })?;
    match String::from_utf8_lossy(&bytes)
        .trim()
        .starts_with("gitdir:")
    {
        true => Ok(true),
        false => Err(LookupError::NotARepository { path: shown() }),
    }
}

/// `path` cleaned lexically, as Go's filepath.Clean cleans it: `.`
/// elements dropped, each `..` taking the element before it (none above
/// the root). Nothing left is the working directory, kept as the empty
/// path (Go's `.`), so a name joined to it reads as Go's filepath.Join
/// writes it: `.gitmodules`, not `./.gitmodules`.
fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir | Component::Prefix(_)) => {}
                Some(Component::ParentDir | Component::CurDir) | None => out.push(".."),
            },
            other => out.push(other),
        }
    }
    out
}

/// The `submodule.<name>.path` values of a `.gitmodules` document, in
/// order.
pub fn parse(content: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut in_submodule = false;
    for line in content.split('\n') {
        let mut line = line.trim();
        if let Some((section, rest)) = section_header(line) {
            in_submodule = section.eq_ignore_ascii_case("submodule");
            line = rest;
        }
        if !in_submodule {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "path" {
            continue;
        }
        let path = config_value(value);
        if !path.is_empty() {
            paths.push(path);
        }
    }
    paths
}

/// A section header split off the front of `line`: its name (up to a
/// space, tab or dot: `[submodule "x"]` and the dotted `[submodule.x]`),
/// trimmed, and what follows the `]`, trimmed. None when the line opens
/// no header. The name is compared without ASCII case, as git-config
/// names compare; Go lowers it whole, which no other spelling of
/// "submodule" survives.
fn section_header(line: &str) -> Option<(&str, &str)> {
    let inner = line.strip_prefix('[')?;
    let end = inner.find(']')?;
    let (inner, rest) = (&inner[..end], &inner[end + 1..]);
    let name = match inner.find([' ', '\t', '.']) {
        Some(cut) => &inner[..cut],
        None => inner,
    };
    Some((name.trim(), rest.trim()))
}

/// A git-config value decoded: `;` and `#` begin a comment outside
/// quotes; a `"` run gives its contents without the quotes, comment
/// characters kept; `\` escapes the next byte (`\n`, `\t` and `\b` name
/// controls, anything else is itself); unquoted whitespace around the
/// value is dropped.
fn config_value(raw: &str) -> String {
    let raw = raw.trim_start_matches([' ', '\t']).as_bytes();
    let mut out: Vec<u8> = Vec::new();
    // How much of `out` survives the trailing trim: through the last
    // byte that is quoted or no space or tab.
    let mut keep = 0;
    let mut quoted = false;
    let mut i = 0;
    while i < raw.len() {
        let (byte, kept) = match raw[i] {
            b'\\' if i + 1 < raw.len() => {
                i += 1;
                let byte = match raw[i] {
                    b'n' => b'\n',
                    b't' => b'\t',
                    b'b' => 0x08,
                    other => other,
                };
                (byte, true)
            }
            b'"' => {
                quoted = !quoted;
                i += 1;
                continue;
            }
            b';' | b'#' if !quoted => break,
            byte => (byte, quoted || !matches!(byte, b' ' | b'\t')),
        };
        out.push(byte);
        if kept {
            keep = out.len();
        }
        i += 1;
    }
    out.truncate(keep);
    String::from_utf8_lossy(&out).into_owned()
}

/// The submodules of the repository `fs`'s working directory is in.
pub struct FsSubmodules<'a> {
    fs: &'a dyn Fs,
}

impl<'a> FsSubmodules<'a> {
    pub fn new(fs: &'a dyn Fs) -> FsSubmodules<'a> {
        FsSubmodules { fs }
    }
}

impl guard_ports::config::Submodules for FsSubmodules<'_> {
    fn paths(&self) -> Result<Vec<String>, Box<dyn coded_diagnostic::Diagnostic>> {
        let cwd = self
            .fs
            .cwd()
            .map_err(|_| Box::new(LookupError::NoStart) as Box<dyn coded_diagnostic::Diagnostic>)?;
        submodule_paths(self.fs, cwd)
            .map_err(|e| Box::new(e) as Box<dyn coded_diagnostic::Diagnostic>)
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
