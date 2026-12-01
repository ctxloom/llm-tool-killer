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

/// A replacement over a span of the text, LSP-style: positions are 1-based
/// lines and columns (in UTF-16 code units), the end exclusive; `text` replaces
/// what the span holds (empty text deletes it).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Edit {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub text: String,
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
    /// 1-based, in UTF-16 code units, as an LSP position counts.
    pub column: u32,
    /// The fix as a replacement, where the fix is mechanical.
    pub edit: Option<Edit>,
}

/// The generation a config was written as, and the one it is read as.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Generation {
    /// As written: 0 for a file with no stamp.
    pub found: u32,
    /// The generation every older one is migrated to, in memory.
    pub current: u32,
}

impl Generation {
    /// Whether the file is older than the generation it is read as.
    pub fn migrated(self) -> bool {
        self.found < self.current
    }
}

/// A config file replaced with its current generation: the copy of what it
/// was is kept at `backup`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Upgraded {
    pub backup: String,
}

/// A config's text, inspected.
#[derive(Debug)]
pub struct Inspected {
    /// The generation it was written as; none when its stamp cannot be read.
    pub generation: Option<Generation>,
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
    /// Set when it was asked to be written as the current generation and
    /// was.
    pub upgraded: Option<Upgraded>,
    pub inspected: Inspected,
}

/// Where the config comes from.
pub trait ConfigSource {
    /// The config at `explicit` (a path), else the nearest one, inspected;
    /// none when there is no config (so
    /// nothing is gated); an error when the file cannot be read. With
    /// `upgrade`, a config of an older generation that holds no problem is
    /// first replaced with its current generation (a backup kept).
    fn inspect(
        &self,
        explicit: Option<&str>,
        upgrade: bool,
    ) -> Result<Option<Found>, Box<dyn Diagnostic>>;
}

/// The words a diagnostic is said in: its message, and the remedy when the
/// catalog has one.
pub trait Words {
    fn message(&self, diagnostic: &dyn Diagnostic) -> String;
    fn fix(&self, diagnostic: &dyn Diagnostic) -> Option<String>;
}

/// What the guard decides against: the config as the rules source loads it.
pub trait RulesSource {
    /// The config at `explicit` (a path), else the nearest one; the
    /// built-in allow-all (no path) when there is none, with the note that
    /// says so. With `upgrade`, an older generation is first written as the
    /// current one (a backup kept).
    fn load(&self, explicit: Option<&str>, upgrade: bool) -> Result<Loaded, Unloaded>;
}

/// A config loaded.
#[derive(Debug)]
pub struct Loaded {
    /// Where it was read from; none for the built-in allow-all.
    pub path: Option<String>,
    pub config: Config,
    /// The generation it was written as; none for the built-in allow-all.
    pub generation: Option<Generation>,
    /// Set when it was written as the current generation.
    pub upgraded: Option<Upgraded>,
    /// Said when there is no config: nothing is gated.
    pub note: Option<Box<dyn Diagnostic>>,
}

/// A config that could not be loaded.
#[derive(Debug)]
pub enum Unloaded {
    /// Something broke: the file cannot be read.
    Failed(Box<dyn Diagnostic>),
    /// The file is read and is refused.
    Declined(Box<dyn Diagnostic>),
}

/// The submodule paths `@submodules` stands for.
pub trait Submodules {
    /// The paths the nearest `.gitmodules` declares; an error when that
    /// cannot be found out, which is not the same as there being none.
    fn paths(&self) -> Result<Vec<String>, Box<dyn Diagnostic>>;
}
