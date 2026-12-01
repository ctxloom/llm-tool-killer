//! A config's text inspected: every problem it holds with its place, the
//! lines each rule occupies, and what it validates to.

use guard_ports::config::Inspected;

/// `text` inspected.
pub fn inspect(_text: &str) -> Inspected {
    Inspected {
        schema_version: None,
        config: None,
        spans: Default::default(),
        problems: Vec::new(),
    }
}

#[cfg(test)]
#[path = "inspect.test.rs"]
mod tests;
