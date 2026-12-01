//! The rules source, inspected: the config the working directory finds,
//! what it parsed to, where each rule sits in the file, and every problem
//! it holds with the line it is on.

use coded_diagnostic::Diagnostic;
use command_rules::Config;

/// The lines a rule occupies in the file, both 1-based and inclusive.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Span {
    pub start_line: u32,
    pub end_line: u32,
}

/// Where each rule is, by its place in its list; a rule the file does not
/// let be placed is absent from the end of its list.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Spans {
    pub rules: Vec<Span>,
    pub path_rules: Vec<Span>,
}

/// One problem of a config, placed in the file.
#[derive(Debug)]
pub struct Located {
    /// What is wrong: its code and args, its message from the catalog.
    pub diagnostic: Box<dyn Diagnostic>,
    /// The id of the rule it is in, when it is in one that has an id.
    pub rule_id: Option<String>,
    /// Where in the document: `rules[1].match.command[0]`,
    /// `defaults.shell`, `schema_version`.
    pub path: String,
    /// 1-based; the nearest place the file has when the thing is absent.
    pub line: u32,
    pub column: u32,
}

/// A config's text, inspected.
#[derive(Debug)]
pub struct Inspected {
    /// The format generation as written, none when unstamped or unreadable.
    pub schema_version: Option<u32>,
    /// What the text validates to; none when it holds any problem.
    pub config: Option<Config>,
    pub spans: Spans,
    /// Every problem, in the order the file reads it.
    pub problems: Vec<Located>,
}

/// A config found, and what it holds.
#[derive(Debug)]
pub struct Found {
    /// Where it was found, as the source names it.
    pub path: String,
    pub inspected: Inspected,
}

/// Where the config comes from.
pub trait ConfigSource {
    /// The nearest config's inspection; none when there is no config (so
    /// nothing is gated); an error when the file cannot be read.
    fn inspect(&self) -> Result<Option<Found>, Box<dyn Diagnostic>>;
}

/// The words a diagnostic is said in: its message, and the remedy when the
/// catalog has one.
pub trait Words {
    fn message(&self, diagnostic: &dyn Diagnostic) -> String;
    fn fix(&self, diagnostic: &dyn Diagnostic) -> Option<String>;
}
