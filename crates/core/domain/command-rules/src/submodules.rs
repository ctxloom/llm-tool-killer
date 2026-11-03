//! `@submodules` expanded ([`Config::expand_submodules`]), as Go's
//! `ExpandSubmodules` expands it.

use std::fmt;

use angzarr_diagnostic::{code, Arg, Diagnostic};
use go_text::quote;

use crate::{valid_glob, Config};

/// A submodule path that is no glob once made a subtree pattern: it would
/// expand into a pattern that never matches, leaving that submodule
/// guarded by nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubmodulesError {
    /// The subtree pattern the path made (`weird[/dir/`).
    pub pattern: String,
}

impl fmt::Display for SubmodulesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        angzarr_diagnostic::display(self, f)
    }
}

impl std::error::Error for SubmodulesError {}

impl Diagnostic for SubmodulesError {
    fn code(&self) -> &str {
        code!("expand-submodules")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("pattern", Arg::Str(quote(&self.pattern)))]
    }
}

impl Config {
    /// Every path rule's [`crate::SUBMODULES`] replaced, where it stands,
    /// by one subtree pattern per submodule path (its backslashes made
    /// slashes, its outer slashes trimmed, a `/` appended; an empty one
    /// dropped). With no submodules the sentinel is dropped, and a rule
    /// left with no pattern matches nothing. The rule's other patterns
    /// keep their places.
    ///
    /// The patterns are checked as the config's own were: a submodule path
    /// with a glob metacharacter is refused, and nothing is expanded,
    /// rather than expanded into a rule that never fires.
    pub fn expand_submodules(&mut self, paths: &[String]) -> Result<(), SubmodulesError> {
        let subtrees: Vec<String> = paths
            .iter()
            .filter_map(|path| {
                let slashed = path.replace('\\', "/");
                let trimmed = slashed.trim_matches('/');
                (!trimmed.is_empty()).then(|| format!("{trimmed}/"))
            })
            .collect();
        if let Some(bad) = subtrees
            .iter()
            .find(|subtree| !valid_glob(subtree.trim_end_matches('/')))
        {
            return Err(SubmodulesError {
                pattern: bad.clone(),
            });
        }
        for rule in &mut self.path_rules {
            if !rule.path.iter().any(|p| p == crate::SUBMODULES) {
                continue;
            }
            rule.path = rule
                .path
                .iter()
                .flat_map(|pattern| match pattern == crate::SUBMODULES {
                    true => subtrees.clone(),
                    false => vec![pattern.clone()],
                })
                .collect();
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "submodules.test.rs"]
mod tests;
