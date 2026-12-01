//! What `manage` says and why it refuses: a [`Notice`] for each thing it
//! reports as it goes, a [`ManageError`] for what stops it. Both are in Go
//! ltk 0.7's words.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};
use go_text::quote;
use guard_ports::EngineError;

/// Something `manage` reports on the way, said on stderr.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Notice {
    /// `--global` dropped a relative `--config` from the hook command.
    GlobalDropsConfig { config: String },
    /// An installed hook's matcher was upgraded in place.
    MatcherUpgraded { old: String, new: String },
    /// The hook is installed.
    Installed {
        engine: String,
        settings: String,
        command: String,
    },
    /// Uninstall found no settings file.
    NothingToUninstall { path: String },
    /// Uninstall found no hook running the command.
    NoMatchingHook { path: String },
    /// The hook is removed.
    Removed { engine: String, path: String },
    /// An existing rules file is kept.
    RulesKept { path: String },
    /// An existing rules file was copied to `backup` before it was replaced.
    RulesBackedUp { backup: String },
    /// A rules file was written.
    RulesWritten { path: String },
}

/// What stops `manage`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ManageError {
    /// `--bin` is empty or blank: the hook it builds could never run.
    BinBlank,
    /// `--engine` names no engine.
    UnknownEngine { name: String },
    /// No engine's configuration is where the command runs.
    NoEngineDetected,
    /// The engine could not find, read or merge into its settings.
    Engine(EngineError),
    /// The settings file could not be read.
    ReadSettings { path: String, ext_err_txt: String },
    /// The settings file could not be written.
    WriteSettings { path: String, ext_err_txt: String },
    /// The engine produced no settings at all.
    EmptySettings { path: String },
    /// The shipped default rules do not parse: a bug.
    DefaultsUnparseable { ext_err_txt: String },
    /// The shipped default rules hold no rule, which would gate nothing.
    DefaultsEmpty { path: String },
    /// Whether the rules file exists could not be told.
    CheckRulesFile { ext_err_txt: String },
    /// The existing rules file could not be backed up.
    BackupFailed { path: String, ext_err_txt: String },
    /// The rules file could not be written.
    WriteRules { path: String, ext_err_txt: String },
    /// A directory could not be made.
    MakeDirectory { path: String, ext_err_txt: String },
}

impl From<EngineError> for ManageError {
    fn from(error: EngineError) -> ManageError {
        ManageError::Engine(error)
    }
}

impl fmt::Display for Notice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl fmt::Display for ManageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl std::error::Error for ManageError {}

fn text(value: &str) -> Arg {
    Arg::Str(value.to_string())
}

impl Diagnostic for Notice {
    fn code(&self) -> &str {
        match self {
            Notice::GlobalDropsConfig { .. } => code!("global-drops-config"),
            Notice::MatcherUpgraded { .. } => code!("matcher-upgraded"),
            Notice::Installed { .. } => code!("installed"),
            Notice::NothingToUninstall { .. } => code!("nothing-to-uninstall"),
            Notice::NoMatchingHook { .. } => code!("no-matching-hook"),
            Notice::Removed { .. } => code!("removed"),
            Notice::RulesKept { .. } => code!("rules-kept"),
            Notice::RulesBackedUp { .. } => code!("rules-backed-up"),
            Notice::RulesWritten { .. } => code!("rules-written"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            Notice::GlobalDropsConfig { config } => vec![("config", text(config))],
            Notice::MatcherUpgraded { old, new } => {
                vec![("old", Arg::Str(quote(old))), ("new", Arg::Str(quote(new)))]
            }
            Notice::Installed {
                engine,
                settings,
                command,
            } => vec![
                ("engine", text(engine)),
                ("settings", text(settings)),
                ("command", text(command)),
            ],
            Notice::NothingToUninstall { path }
            | Notice::NoMatchingHook { path }
            | Notice::RulesKept { path }
            | Notice::RulesWritten { path } => vec![("path", text(path))],
            Notice::Removed { engine, path } => {
                vec![("engine", text(engine)), ("path", text(path))]
            }
            Notice::RulesBackedUp { backup } => vec![("backup", text(backup))],
        }
    }
}

impl Diagnostic for ManageError {
    fn code(&self) -> &str {
        match self {
            ManageError::BinBlank => code!("bin-blank"),
            ManageError::UnknownEngine { .. } => code!("unknown-engine"),
            ManageError::NoEngineDetected => code!("no-engine-detected"),
            ManageError::Engine(error) => error.code(),
            ManageError::ReadSettings { .. } => code!("read-settings"),
            ManageError::WriteSettings { .. } => code!("write-settings"),
            ManageError::EmptySettings { .. } => code!("empty-settings"),
            ManageError::DefaultsUnparseable { .. } => code!("defaults-unparseable"),
            ManageError::DefaultsEmpty { .. } => code!("defaults-empty"),
            ManageError::CheckRulesFile { .. } => code!("check-rules-file"),
            ManageError::BackupFailed { .. } => code!("backup-failed"),
            ManageError::WriteRules { .. } => code!("write-rules"),
            ManageError::MakeDirectory { .. } => code!("make-directory"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        match self {
            ManageError::BinBlank | ManageError::NoEngineDetected => Vec::new(),
            ManageError::UnknownEngine { name } => vec![("name", Arg::Str(quote(name)))],
            ManageError::Engine(error) => error.args(),
            ManageError::ReadSettings { path, ext_err_txt }
            | ManageError::WriteSettings { path, ext_err_txt }
            | ManageError::BackupFailed { path, ext_err_txt }
            | ManageError::WriteRules { path, ext_err_txt }
            | ManageError::MakeDirectory { path, ext_err_txt } => {
                vec![("path", text(path)), ("ext_err_txt", text(ext_err_txt))]
            }
            ManageError::EmptySettings { path } | ManageError::DefaultsEmpty { path } => {
                vec![("path", text(path))]
            }
            ManageError::DefaultsUnparseable { ext_err_txt }
            | ManageError::CheckRulesFile { ext_err_txt } => {
                vec![("ext_err_txt", text(ext_err_txt))]
            }
        }
    }
}

/// This crate's en-US messages, its name first. An error of an engine is
/// worded by the ports' catalog, which the binary's lists too.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines (an engine's error is
/// the ports').
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let s = |v: &str| v.to_string();
    let detail = |path: &str| (s(path), s("permission denied"));
    let (path, ext_err_txt) = detail(".ltk/config.yaml");
    vec![
        Box::new(Notice::GlobalDropsConfig {
            config: s(".ltk/config.yaml"),
        }),
        Box::new(Notice::MatcherUpgraded {
            old: s("Bash"),
            new: s("Bash|Edit"),
        }),
        Box::new(Notice::Installed {
            engine: s("claude-code"),
            settings: s(".claude/settings.json"),
            command: s("ltk evaluate"),
        }),
        Box::new(Notice::NothingToUninstall {
            path: s(".claude/settings.json"),
        }),
        Box::new(Notice::NoMatchingHook {
            path: s(".claude/settings.json"),
        }),
        Box::new(Notice::Removed {
            engine: s("claude-code"),
            path: s(".claude/settings.json"),
        }),
        Box::new(Notice::RulesKept { path: path.clone() }),
        Box::new(Notice::RulesBackedUp {
            backup: s(".ltk/config.yaml.bak"),
        }),
        Box::new(Notice::RulesWritten { path: path.clone() }),
        Box::new(ManageError::BinBlank),
        Box::new(ManageError::UnknownEngine { name: s("bogus") }),
        Box::new(ManageError::NoEngineDetected),
        Box::new(ManageError::ReadSettings {
            path: path.clone(),
            ext_err_txt: ext_err_txt.clone(),
        }),
        Box::new(ManageError::WriteSettings {
            path: path.clone(),
            ext_err_txt: ext_err_txt.clone(),
        }),
        Box::new(ManageError::EmptySettings { path: path.clone() }),
        Box::new(ManageError::DefaultsUnparseable {
            ext_err_txt: s("line 1"),
        }),
        Box::new(ManageError::DefaultsEmpty { path: path.clone() }),
        Box::new(ManageError::CheckRulesFile {
            ext_err_txt: ext_err_txt.clone(),
        }),
        Box::new(ManageError::BackupFailed {
            path: path.clone(),
            ext_err_txt: ext_err_txt.clone(),
        }),
        Box::new(ManageError::WriteRules {
            path: path.clone(),
            ext_err_txt: ext_err_txt.clone(),
        }),
        Box::new(ManageError::MakeDirectory { path, ext_err_txt }),
    ]
}

#[cfg(test)]
#[path = "diagnostics.test.rs"]
mod tests;
