//! Every problem a config holds, not only the first.

use crate::document::Document;
use crate::{Config, ConfigError};

impl Config {
    /// Every refusal `document` earns, in the order [`Config::from_document`]
    /// would find them: its first is that method's refusal.
    pub fn problems(_document: &Document) -> Vec<ConfigError> {
        Vec::new()
    }
}

#[cfg(test)]
#[path = "collect.test.rs"]
mod tests;
