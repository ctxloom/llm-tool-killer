//! Help as cobra lays it out (cobra 1.10.2's default help and usage
//! functions, pflag's flag usages), over a tree of [`Spec`]s: the help Go
//! ltk prints, for whatever commands and flags the tree holds.
//!
//! - **Help:** the command's long text (or its short line), right-trimmed,
//!   and a blank line; then its usage, when it runs or groups commands.
//! - **Usage:** the usage line (`<path> [flags]` when it takes flags) for a
//!   command that runs, `<path> [command]` for one that groups commands;
//!   its examples; the commands under it, sorted, each padded to the
//!   longest name among them (11 at least); its own flags and then the
//!   flags it inherits, each list sorted and aligned on its own; the
//!   closing `Use "<path> [command] --help"` line.
//! - **A flag's line:** `  -x, --name` or `      --name`, ` string` for a
//!   text flag, padded to the list's longest, then its usage and a
//!   non-empty text default as `(default "x")`.
//! - **The default flags:** a command's help lists `-h, --help` (`help
//!   for <name>`) and the root's `-v, --version` (`version for <name>`),
//!   which cobra adds as the command runs. The root's usage printed for an
//!   unknown help topic lists neither: the root never ran.

use crate::cobra::{flags, Defaults, Entry, FlagKind, Spec};
use crate::go_text::{quote, quote_words};

/// The help of the command at the end of `path` (the root first).
pub(crate) fn help<A>(path: &[&Spec<A>]) -> String {
    let mut out = String::new();
    let Some(command) = path.last() else {
        return out;
    };
    let text = match command.long.is_empty() {
        true => &command.short,
        false => &command.long,
    };
    let text = text.trim_end();
    if !text.is_empty() {
        out.push_str(text);
        out.push_str("\n\n");
    }
    if command.runs() || !command.commands.is_empty() {
        out.push_str(&usage(path, Defaults::Added));
    }
    out
}

/// What the `help` command prints for `words` that name no command:
/// cobra's `Unknown help topic` line, then the root's usage.
pub(crate) fn unknown_topic<A>(root: &Spec<A>, words: &[String]) -> String {
    format!(
        "Unknown help topic {}\n{}",
        quote_words(words),
        usage(&[root], Defaults::NotYet)
    )
}

/// The commands' names along `path`, space-separated: cobra's
/// CommandPath.
fn command_path<A>(path: &[&Spec<A>]) -> String {
    let names: Vec<&str> = path.iter().map(|c| c.name()).collect();
    names.join(" ")
}

/// The least a command's name is padded to in its parent's list.
const MIN_NAME_PADDING: usize = 11;

/// The usage of the command at the end of `path` (cobra's
/// defaultUsageFunc).
fn usage<A>(path: &[&Spec<A>], defaults: Defaults) -> String {
    let Some(command) = path.last() else {
        return String::new();
    };
    let flags = flags(path, defaults);
    let last = path.len() - 1;
    let lists = command.commands.iter().any(Spec::available);
    let mut out = String::from("Usage:");
    if command.runs() {
        let parent = command_path(&path[..last]);
        let mut line = match parent.is_empty() {
            true => command.usage.clone(),
            false => format!("{parent} {}", command.usage),
        };
        if !flags.is_empty() && !line.contains("[flags]") {
            line.push_str(" [flags]");
        }
        out.push_str(&format!("\n  {line}"));
    }
    if lists {
        out.push_str(&format!("\n  {} [command]", command_path(path)));
    }
    if !command.example.is_empty() {
        out.push_str(&format!("\n\nExamples:\n{}", command.example));
    }
    if lists {
        out.push_str("\n\nAvailable Commands:");
        let padding = command
            .commands
            .iter()
            .map(|c| c.name().len())
            .fold(MIN_NAME_PADDING, usize::max);
        let mut listed: Vec<&Spec<A>> = command
            .commands
            .iter()
            .filter(|c| c.available() || c.name() == "help")
            .collect();
        listed.sort_by(|a, b| a.name().cmp(b.name()));
        for c in listed {
            out.push_str(&format!("\n  {:<padding$} {}", c.name(), c.short));
        }
    }
    let (own, inherited): (Vec<Entry>, Vec<Entry>) =
        flags.into_iter().partition(|e| e.defined_at == last);
    if !own.is_empty() {
        out.push_str(&format!("\n\nFlags:\n{}", flag_usages(own).trim_end()));
    }
    if !inherited.is_empty() {
        out.push_str(&format!(
            "\n\nGlobal Flags:\n{}",
            flag_usages(inherited).trim_end()
        ));
    }
    if lists {
        out.push_str(&format!(
            "\n\nUse \"{} [command] --help\" for more information about a command.",
            command_path(path)
        ));
    }
    out.push('\n');
    out
}

/// Flags' lines as pflag's FlagUsages writes them: sorted by name, each
/// usage aligned two past the longest flag.
fn flag_usages(mut entries: Vec<Entry>) -> String {
    entries.sort_by(|a, b| a.flag.name.cmp(b.flag.name));
    let lines: Vec<(String, String)> = entries
        .iter()
        .map(|e| {
            let flag = &e.flag;
            let mut line = match flag.kind {
                FlagKind::Switch {
                    shorthand: Some(letter),
                } => format!("  -{}, --{}", char::from(letter), flag.name),
                _ => format!("      --{}", flag.name),
            };
            let (name, mut usage) = unquote_usage(&flag.usage, flag.kind);
            if !name.is_empty() {
                line.push(' ');
                line.push_str(&name);
            }
            if let FlagKind::Text { default } = flag.kind {
                if !default.is_empty() {
                    usage.push_str(&format!(" (default {})", quote(default)));
                }
            }
            (line, usage)
        })
        .collect();
    let longest = lines.iter().map(|(line, _)| line.len()).max().unwrap_or(0);
    lines
        .into_iter()
        .map(|(line, usage)| format!("{line:<longest$}   {usage}\n"))
        .collect()
}

/// A flag's usage and the name its line shows for its value (pflag's
/// UnquoteUsage): a backquoted word in the usage, unquoted there, else
/// `string` for a text flag and nothing for a switch.
fn unquote_usage(usage: &str, kind: FlagKind) -> (String, String) {
    if let Some((before, after)) = usage.split_once('`') {
        if let Some((name, rest)) = after.split_once('`') {
            return (name.to_string(), format!("{before}{name}{rest}"));
        }
    }
    let name = match kind {
        FlagKind::Text { .. } => "string",
        FlagKind::Switch { .. } => "",
    };
    (name.to_string(), usage.to_string())
}

#[cfg(test)]
#[path = "help.test.rs"]
mod tests;
