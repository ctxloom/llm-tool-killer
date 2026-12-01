//! The command line as Go ltk reads it: cobra finding the command, pflag
//! parsing its flags (cobra 1.10.2, pflag 1.0.10, the versions Go ltk 0.7
//! links). Parity with Go is the owner's ruling (2026-11-02, "parity with
//! golang version"), and every answer ltk gives a malformed command line
//! (which word is a command, which a flag's value, what an error names,
//! when help wins and which `--format` an error is reported in) follows
//! from how these two read the words, so they are read here the same way,
//! over a tree of [`Spec`]s.
//!
//! - **Finding** ([`read`]): from the root, the first word that is no flag
//!   and no flag's value names the next command (cobra's `stripFlags`: a
//!   `--name` or a two-character `-x` with no `=` takes the next word as
//!   its value unless it is a switch the command already knows, and `--`
//!   ends the search). The default help and version flags are not known
//!   yet while finding, so `-h version` reads `version` as `-h`'s value.
//!   Words left at the root that name no command are an unknown command,
//!   with cobra's suggestions.
//! - **Parsing**: the found command's flags are its own, then its parents'
//!   persistent ones it does not shadow, then `-h`/`--help` and, on the
//!   root, `-v`/`--version`. Each word is read as pflag reads it, left to
//!   right, flags and positional words interspersed, `--` ending the flags;
//!   the first malformed word ends the parse, with whatever flags were set
//!   before it kept ([`Reading::Failed`]), which is what decides whether
//!   the error is reported in a structured `--format`.
//! - **Answering**: help when asked for (or the command only groups
//!   others), the version line when asked for on the root, the `help`
//!   command's topic, else the command's action.

/// One command: what cobra's `Command` declares that ltk uses.
#[derive(Clone, Debug)]
pub(crate) struct Spec<A> {
    /// The command's `Use`: its name, then whatever the usage line shows
    /// after it (`help [command]`).
    pub(crate) usage: String,
    /// One line, in its parent's command list.
    pub(crate) short: String,
    /// The help's text; the short line when empty.
    pub(crate) long: String,
    /// The help's examples, as written.
    pub(crate) example: String,
    pub(crate) kind: Kind<A>,
    /// The flags only this command takes.
    pub(crate) local: Vec<Flag>,
    /// The flags this command and every command under it take.
    pub(crate) persistent: Vec<Flag>,
    /// The commands under it, in the order added.
    pub(crate) commands: Vec<Spec<A>>,
}

/// What a command does when it is the one found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind<A> {
    /// Groups the commands under it: found alone, it answers its help.
    Group,
    /// Cobra's `help` command: answers the help of the command its words
    /// name.
    Help,
    /// Runs its action.
    Runs(A),
    /// Runs its action, and takes no words that are no flag's (cobra's
    /// `NoArgs`): one is an unknown command, named by the command's path.
    RunsWithoutArgs(A),
}

/// One flag, as pflag declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Flag {
    pub(crate) name: &'static str,
    /// The help's line for it.
    pub(crate) usage: String,
    pub(crate) kind: FlagKind,
}

/// What a flag takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlagKind {
    /// A string: `--name value` or `--name=value`, else `default`.
    Text { default: &'static str },
    /// A bool: set by `--name` (or `--name=<bool>`), and by its one-letter
    /// shorthand, alone or in a cluster (`-hv`), when it has one.
    Switch { shorthand: Option<u8> },
}

/// How a command line reads.
#[derive(Debug)]
pub(crate) enum Reading<'t, A> {
    /// The found command runs: its action and its flags (the words that
    /// are no flag's it ignores, as every Go ltk command does).
    Run {
        action: &'t A,
        values: Values,
        /// The words that are no flag's: a command that takes none says so.
        operands: Vec<String>,
    },
    /// The help of the command at the end of `path` (the root first).
    Help(Vec<&'t Spec<A>>),
    /// The `help` command's words name no command: these words.
    UnknownTopic(Vec<String>),
    /// The root's `--version`.
    Version,
    /// The words do not read: why, and the flags set before it.
    Failed { error: Usage, values: Values },
}

/// Why a command line does not read, in what cobra's and pflag's errors
/// name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Usage {
    /// `--name`, a flag the command does not take: its name, any `=value`
    /// dropped.
    UnknownFlag { name: String },
    /// A shorthand the command does not take: its byte (pflag reads the
    /// cluster a byte at a time), and the cluster from it on.
    UnknownShorthand { shorthand: u8, cluster: String },
    /// A text flag last, with no value: the word as written.
    NeedsArgument { word: String },
    /// `---x` or `--=x`: the word.
    BadSyntax { word: String },
    /// A switch given a value that is no bool: the value, and the flag as
    /// pflag names it (`-h, --help`).
    NotABool { value: String, flag: String },
    /// A word at the root that names no command: the word, the root's
    /// name, and the commands it may have meant, in the order added.
    UnknownCommand {
        command: String,
        program: String,
        suggestions: Vec<String>,
    },
}

impl<A> Spec<A> {
    /// The command's name: its usage's first word.
    pub(crate) fn name(&self) -> &str {
        self.usage.split(' ').next().unwrap_or_default()
    }

    /// Whether it does something when found: cobra's `Runnable`.
    pub(crate) fn runs(&self) -> bool {
        !matches!(self.kind, Kind::Group)
    }

    /// Whether its parent's list shows it, and suggests it: cobra's
    /// `IsAvailableCommand` (the help command is listed by name instead).
    pub(crate) fn available(&self) -> bool {
        match self.kind {
            Kind::Help => false,
            Kind::Runs(_) | Kind::RunsWithoutArgs(_) => true,
            Kind::Group => self.commands.iter().any(Spec::available),
        }
    }
}

impl Flag {
    /// The flag as pflag names it in an error: `-h, --help` or `--name`.
    fn named(&self) -> String {
        match self.kind {
            FlagKind::Switch {
                shorthand: Some(letter),
            } => format!("-{}, --{}", char::from(letter), self.name),
            _ => format!("--{}", self.name),
        }
    }

    fn shorthand(&self) -> Option<u8> {
        match self.kind {
            FlagKind::Switch { shorthand } => shorthand,
            FlagKind::Text { .. } => None,
        }
    }

    fn is_switch(&self) -> bool {
        matches!(self.kind, FlagKind::Switch { .. })
    }
}

/// Whether a command's flags include the ones cobra adds as it runs it:
/// `-h, --help`, and on the root `-v, --version`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Defaults {
    /// Not yet: while cobra finds the command, and for the root's usage
    /// under an unknown help topic.
    NotYet,
    /// Added: while the command parses its words, and in its help.
    Added,
}

/// One flag a command takes, where along its path it is defined (0 for
/// the root), and what the words set it to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) flag: Flag,
    pub(crate) defined_at: usize,
    setting: Setting,
}

/// What a flag is set to.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Setting {
    /// A text flag: the last value a word gave it, if any.
    Text(Option<String>),
    /// A switch, off unless a word set it.
    Switch(State),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum State {
    On,
    Off,
}

/// The flags of the command at the end of `path` (the root first), as
/// cobra merges them: its own, then each parent's persistent ones from the
/// nearest up, a name taken once; then, when `defaults` are added, help
/// and the root's version.
pub(crate) fn flags<A>(path: &[&Spec<A>], defaults: Defaults) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let last = path.len().saturating_sub(1);
    let add = |flag: &Flag, defined_at: usize, entries: &mut Vec<Entry>| {
        if entries.iter().all(|e| e.flag.name != flag.name) {
            let setting = match flag.kind {
                FlagKind::Text { .. } => Setting::Text(None),
                FlagKind::Switch { .. } => Setting::Switch(State::Off),
            };
            entries.push(Entry {
                flag: flag.clone(),
                defined_at,
                setting,
            });
        }
    };
    if let Some(command) = path.last() {
        for flag in command.local.iter().chain(&command.persistent) {
            add(flag, last, &mut entries);
        }
    }
    for (at, parent) in path.iter().enumerate().rev().skip(1) {
        for flag in &parent.persistent {
            add(flag, at, &mut entries);
        }
    }
    if defaults == Defaults::Added {
        let name = path.last().map(|c| c.name()).unwrap_or_default();
        let switch = |name: &'static str, usage: String, letter: u8, entries: &[Entry]| Flag {
            name,
            usage,
            kind: FlagKind::Switch {
                shorthand: entries
                    .iter()
                    .all(|e| e.flag.shorthand() != Some(letter))
                    .then_some(letter),
            },
        };
        let help = switch(HELP, format!("help for {name}"), b'h', &entries);
        add(&help, last, &mut entries);
        if last == 0 {
            let version = switch(VERSION, format!("version for {name}"), b'v', &entries);
            add(&version, last, &mut entries);
        }
    }
    entries
}

/// The flag cobra adds to every command it runs, and the one it adds to
/// the root.
const HELP: &str = "help";
const VERSION: &str = "version";

/// The flags a parse set, and the command's flags' defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Values {
    entries: Vec<Entry>,
}

impl Values {
    /// The value given to the root's own flag `name`, if a word set it:
    /// what cobra's `Explicit(root)` reads. A command that shadows it with
    /// one of its own leaves it unset.
    pub(crate) fn on_root(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|e| e.flag.name == name && e.defined_at == 0)
            .and_then(|e| match &e.setting {
                Setting::Text(given) => given.as_deref(),
                Setting::Switch(_) => None,
            })
    }

    /// The text flag `name`'s value: the last word that set it, else its
    /// default.
    pub(crate) fn text(&self, name: &str) -> Option<&str> {
        let entry = self.entries.iter().find(|e| e.flag.name == name)?;
        match (&entry.setting, entry.flag.kind) {
            (Setting::Text(Some(given)), _) => Some(given),
            (_, FlagKind::Text { default }) => Some(default),
            (_, FlagKind::Switch { .. }) => None,
        }
    }

    /// The text flag `name`'s value, only if a word set it.
    pub(crate) fn given(&self, name: &str) -> Option<&str> {
        let entry = self.entries.iter().find(|e| e.flag.name == name)?;
        match &entry.setting {
            Setting::Text(given) => given.as_deref(),
            Setting::Switch(_) => None,
        }
    }

    pub(crate) fn on(&self, name: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.flag.name == name && e.setting == Setting::Switch(State::On))
    }

    /// Set `entry` from `value`, as pflag's Set: a switch takes only a
    /// bool (strconv.ParseBool).
    fn set(&mut self, at: usize, value: &str) -> Result<(), Usage> {
        let entry = &mut self.entries[at];
        entry.setting = match entry.setting {
            Setting::Text(_) => Setting::Text(Some(value.to_string())),
            Setting::Switch(_) => Setting::Switch(match value {
                "1" | "t" | "T" | "TRUE" | "true" | "True" => State::On,
                "0" | "f" | "F" | "FALSE" | "false" | "False" => State::Off,
                _ => {
                    return Err(Usage::NotABool {
                        value: value.to_string(),
                        flag: entry.flag.named(),
                    })
                }
            }),
        };
        Ok(())
    }

    fn named(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.flag.name == name)
    }

    fn shorthand(&self, letter: u8) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e.flag.shorthand() == Some(letter))
    }
}

/// Whether `word`, finding a command among `flags`, takes the next word
/// as its value (cobra's stripFlags): `--name` or `-x` with no `=`, unless
/// a switch the command knows.
fn takes_a_value(word: &str, flags: &[Entry]) -> bool {
    if word.contains('=') {
        return false;
    }
    if let Some(name) = word.strip_prefix("--") {
        return !flags
            .iter()
            .any(|e| e.flag.name == name && e.flag.is_switch());
    }
    word.len() == 2
        && word.starts_with('-')
        && !flags
            .iter()
            .any(|e| e.flag.shorthand() == word.as_bytes().get(1).copied())
}

/// The words of `words` that may name commands (cobra's stripFlags): none
/// after `--`, none that is a flag or a flag's value. (Cobra stops at a
/// flag taking a value with at most one word left, which is the same as
/// skipping that word.)
fn commands_named(words: &[String], flags: &[Entry]) -> Vec<String> {
    let mut named = Vec::new();
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        if word == "--" {
            break;
        }
        if takes_a_value(word, flags) {
            at += 1;
        } else if !word.is_empty() && !word.starts_with('-') {
            named.push(word.clone());
        }
    }
    named
}

/// `words` without the first `command` that is no flag's value (cobra's
/// argsMinusFirstX).
fn without(words: &[String], command: &str, flags: &[Entry]) -> Vec<String> {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word == "--" {
            break;
        }
        if takes_a_value(word, flags) {
            at += 2;
            continue;
        }
        if word == command {
            let mut rest = words.to_vec();
            rest.remove(at);
            return rest;
        }
        at += 1;
    }
    words.to_vec()
}

/// The command `words` name from `root` (cobra's Find), with the words
/// left for it, or the unknown command left at the root.
fn find<'t, A>(
    root: &'t Spec<A>,
    words: &[String],
) -> Result<(Vec<&'t Spec<A>>, Vec<String>), Usage> {
    let mut path = vec![root];
    let mut rest = words.to_vec();
    loop {
        let flags = flags(&path, Defaults::NotYet);
        let named = commands_named(&rest, &flags);
        let command = path.last().copied().unwrap_or(root);
        let next = named
            .first()
            .and_then(|name| command.commands.iter().find(|c| c.name() == name));
        match (next, named.first()) {
            (Some(next), Some(name)) => {
                rest = without(&rest, name, &flags);
                path.push(next);
            }
            (None, Some(name)) if path.len() == 1 && !root.commands.is_empty() => {
                return Err(Usage::UnknownCommand {
                    command: name.clone(),
                    program: root.name().to_string(),
                    suggestions: suggestions(root, name),
                });
            }
            _ => return Ok((path, rest)),
        }
    }
}

/// The root's commands `typed` may have meant (cobra's SuggestionsFor):
/// within two edits of the name, or a prefix of it, either ignoring case.
fn suggestions<A>(root: &Spec<A>, typed: &str) -> Vec<String> {
    let typed = typed.to_lowercase();
    root.commands
        .iter()
        .filter(|c| c.available())
        .map(|c| c.name().to_string())
        .filter(|name| {
            let name = name.to_lowercase();
            distance(&typed, &name) <= SUGGESTION_DISTANCE || name.starts_with(&typed)
        })
        .collect()
}

/// Cobra's SuggestionsMinimumDistance default.
const SUGGESTION_DISTANCE: usize = 2;

/// The Levenshtein distance between `s` and `t`, over their bytes (cobra's
/// ld).
fn distance(s: &str, t: &str) -> usize {
    let (s, t) = (s.as_bytes(), t.as_bytes());
    let mut row: Vec<usize> = (0..=s.len()).collect();
    for (j, &tc) in t.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = j + 1;
        for (i, &sc) in s.iter().enumerate() {
            let above = row[i + 1];
            row[i + 1] = match sc == tc {
                true => diagonal,
                false => 1 + diagonal.min(above).min(row[i]),
            };
            diagonal = above;
        }
    }
    row[s.len()]
}

/// Parse `words` into `values` as pflag does (interspersed, `--` ending
/// the flags): the words that are no flag's, or why one does not read.
fn parse(words: &[String], values: &mut Values) -> Result<Vec<String>, Usage> {
    let mut args = Vec::new();
    let mut at = 0;
    while let Some(word) = words.get(at) {
        at += 1;
        if word.len() < 2 || !word.starts_with('-') {
            args.push(word.clone());
        } else if word == "--" {
            args.extend_from_slice(&words[at..]);
            break;
        } else if word.starts_with("--") {
            at += long(word, &words[at..], values)?;
        } else {
            short(word, values)?;
        }
    }
    Ok(args)
}

/// `--name`, `--name=value` or `--name value`: how many of `next` it took.
fn long(word: &str, next: &[String], values: &mut Values) -> Result<usize, Usage> {
    let name = &word[2..];
    if name.is_empty() || name.starts_with('-') || name.starts_with('=') {
        return Err(Usage::BadSyntax {
            word: word.to_string(),
        });
    }
    let (name, given) = match name.split_once('=') {
        Some((name, value)) => (name, Some(value)),
        None => (name, None),
    };
    let at = values.named(name).ok_or_else(|| Usage::UnknownFlag {
        name: name.to_string(),
    })?;
    let (value, took) = match (given, values.entries[at].flag.is_switch(), next.first()) {
        (Some(value), _, _) => (value, 0),
        (None, true, _) => ("true", 0),
        (None, false, Some(value)) => (value.as_str(), 1),
        (None, false, None) => {
            return Err(Usage::NeedsArgument {
                word: word.to_string(),
            })
        }
    };
    values.set(at, value)?;
    Ok(took)
}

/// A cluster of shorthands (`-hv`, `-h=false`), a byte at a time; every
/// shorthand is a switch's, so it takes none of the words after it.
fn short(word: &str, values: &mut Values) -> Result<(), Usage> {
    let mut cluster = &word[1..];
    while let Some(&letter) = cluster.as_bytes().first() {
        if cluster.starts_with("test.") {
            break;
        }
        let at = values
            .shorthand(letter)
            .ok_or_else(|| Usage::UnknownShorthand {
                shorthand: letter,
                cluster: cluster.to_string(),
            })?;
        let value = match cluster.as_bytes().get(1) {
            Some(b'=') if cluster.len() > 2 => {
                let value = &cluster[2..];
                cluster = "";
                value
            }
            _ => {
                cluster = &cluster[1..];
                "true"
            }
        };
        values.set(at, value)?;
    }
    Ok(())
}

/// Read `words` (the program's name not among them) against the tree at
/// `root`, as cobra and pflag read them.
pub(crate) fn read<'t, A>(root: &'t Spec<A>, words: &[String]) -> Reading<'t, A> {
    let (path, rest) = match find(root, words) {
        Ok(found) => found,
        Err(error) => {
            return Reading::Failed {
                error,
                values: Values::default(),
            }
        }
    };
    let mut values = Values {
        entries: flags(&path, Defaults::Added),
    };
    let args = match parse(&rest, &mut values) {
        Ok(args) => args,
        Err(error) => return Reading::Failed { error, values },
    };
    let command = path.last().copied().unwrap_or(root);
    if values.on(HELP) {
        return Reading::Help(path);
    }
    if path.len() == 1 && values.on(VERSION) {
        return Reading::Version;
    }
    match &command.kind {
        // A group answers its help; a word after it is a command it has not.
        Kind::Group => match args.first() {
            Some(word) if path.len() > 1 => Reading::Failed {
                error: Usage::UnknownCommand {
                    command: word.clone(),
                    program: path
                        .iter()
                        .map(|spec| spec.name())
                        .collect::<Vec<_>>()
                        .join(" "),
                    suggestions: Vec::new(),
                },
                values,
            },
            _ => Reading::Help(path),
        },
        Kind::Help => match find(root, &args) {
            Ok((topic, _)) => Reading::Help(topic),
            Err(_) => Reading::UnknownTopic(args),
        },
        Kind::Runs(action) => Reading::Run {
            action,
            values,
            operands: args,
        },
        Kind::RunsWithoutArgs(action) => match args.first() {
            None => Reading::Run {
                action,
                values,
                operands: Vec::new(),
            },
            Some(word) => Reading::Failed {
                error: Usage::UnknownCommand {
                    command: word.clone(),
                    program: path
                        .iter()
                        .map(|spec| spec.name())
                        .collect::<Vec<_>>()
                        .join(" "),
                    suggestions: Vec::new(),
                },
                values,
            },
        },
    }
}

#[cfg(test)]
#[path = "cobra.test.rs"]
mod tests;
