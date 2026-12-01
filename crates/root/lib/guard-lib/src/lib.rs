//! The wiring of the default adapters the binary composes: the rules files
//! `manage install` scaffolds (Go ltk's own, embedded as they are), and the
//! count of the rules a rules file holds.

use command_rules::document::Document;
use command_rules::Config;
use guard_ports::{RuleCounter, Starters};

/// The shipped default rules, `sample.ltk.yaml`: written by `manage install`
/// unless `--no-default-rules`. It is stamped as Go ltk 0.7 reads it, so the
/// Go binary reads what this one scaffolds.
pub const DEFAULT_RULES: &str = include_str!("sample.ltk.yaml");

/// A valid config with no rules, `empty.ltk.yaml`, for the user to fill in.
pub const EMPTY_RULES: &str = include_str!("empty.ltk.yaml");

/// The rules files `manage install` scaffolds.
pub const STARTERS: Starters<'static> = Starters {
    defaults: DEFAULT_RULES,
    empty: EMPTY_RULES,
};

/// Counts the rules of a rules file as the rule language reads it: command
/// rules and file rules together.
#[derive(Copy, Clone, Debug, Default)]
pub struct RulesInText;

impl RuleCounter for RulesInText {
    fn count(&self, text: &str) -> Result<usize, String> {
        let document = serde_saphyr::from_str::<Option<Document>>(text)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        let config = Config::from_document(document).map_err(|e| e.to_string())?;
        Ok(config.rules.len() + config.path_rules.len())
    }
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
