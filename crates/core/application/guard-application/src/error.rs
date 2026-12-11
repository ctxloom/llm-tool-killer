//! What the config's use cases refuse with.

use std::fmt;

use coded_diagnostic::{code, Arg, Diagnostic};

/// The config has problems, so there are no effective rules to show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ConfigInvalid {
    pub path: String,
    pub count: usize,
}

impl fmt::Display for ConfigInvalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for ConfigInvalid {
    fn code(&self) -> &str {
        code!("config-invalid")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("path", Arg::Str(self.path.clone())),
            ("count", Arg::Uint(self.count as u64)),
        ]
    }
}

/// `--shell` names no dialect.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownShell {
    pub value: String,
}

impl fmt::Display for UnknownShell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnknownShell {
    fn code(&self) -> &str {
        code!("unknown-shell")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let known: Vec<&str> = command_graph::Shell::ALL.iter().map(|s| s.name()).collect();
        vec![
            ("value", Arg::Str(self.value.clone())),
            ("known", Arg::Str(known.join(", "))),
        ]
    }
}

/// A warning: `$SHELL` names a shell with no dialect here, so the command
/// was parsed as the fallback.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownHostShell {
    pub value: String,
    pub parsed_as: String,
}

impl fmt::Display for UnknownHostShell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnknownHostShell {
    fn code(&self) -> &str {
        code!("unknown-host-shell")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("value", Arg::Str(self.value.clone())),
            ("parsed_as", Arg::Str(self.parsed_as.clone())),
        ]
    }
}

/// A warning: the analysis failed on a bug of ltk's, and the action was
/// decided as one that does not parse.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct InternalError {
    pub subject: String,
    pub detail: String,
    /// `ALLOWED` or `DENIED`.
    pub outcome: String,
}

impl fmt::Display for InternalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for InternalError {
    fn code(&self) -> &str {
        code!("internal-error")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("subject", Arg::Str(self.subject.clone())),
            ("detail", Arg::Str(self.detail.clone())),
            ("outcome", Arg::Str(self.outcome.clone())),
        ]
    }
}

/// No frontend is registered for a dialect (Go's `ErrUnsupportedShell`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnsupportedShell {
    pub shell: command_graph::Shell,
}

impl fmt::Display for UnsupportedShell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

/// Why the hook denies instead of deciding. A hook host reads a non-zero
/// exit as an ALLOW, so every failure of the hook's own is a deny: each of
/// these is the reason a deny carries, in Go ltk 0.7's words, and the agent
/// relays it to the user. Quoted values are Go's `%q`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FailClosed {
    /// `--engine` names no adapter.
    UnknownEngine { program: String, name: String },
    /// `--shell` names no dialect.
    BadShell {
        program: String,
        shell: String,
        known: String,
    },
    /// The rules config was named or found but does not load.
    ConfigUnloaded { program: String, why: String },
    /// `@submodules` could not be expanded.
    SubmodulesUnresolved { program: String, why: String },
    /// The lock record could not be read, so no edit can be judged.
    LocksUnreadable { program: String, why: String },
    /// The payload could not be read from stdin.
    PayloadUnreadable { program: String, why: String },
    /// The payload is not one the engine's wire decodes.
    PayloadUndecodable { program: String, why: String },
    /// The installed matcher fired on a tool the adapter does not read.
    UngatedTool {
        program: String,
        engine: String,
        tool: String,
    },
}

impl fmt::Display for FailClosed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnsupportedShell {
    fn code(&self) -> &str {
        code!("unsupported-shell")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("shell", Arg::Str(self.shell.name().to_string()))]
    }
}

impl Diagnostic for FailClosed {
    fn code(&self) -> &str {
        match self {
            FailClosed::UnknownEngine { .. } => code!("deny-unknown-engine"),
            FailClosed::BadShell { .. } => code!("deny-unknown-shell"),
            FailClosed::ConfigUnloaded { .. } => code!("deny-config-unloaded"),
            FailClosed::SubmodulesUnresolved { .. } => code!("deny-submodules-unresolved"),
            FailClosed::LocksUnreadable { .. } => code!("deny-locks-unreadable"),
            FailClosed::PayloadUnreadable { .. } => code!("deny-payload-unreadable"),
            FailClosed::PayloadUndecodable { .. } => code!("deny-payload-undecodable"),
            FailClosed::UngatedTool { .. } => code!("deny-ungated-tool"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let text = |name, value: &String| (name, Arg::Str(value.clone()));
        match self {
            FailClosed::UnknownEngine { program, name } => vec![
                text("program", program),
                ("name", Arg::Str(go_text::quote(name))),
            ],
            FailClosed::BadShell {
                program,
                shell,
                known,
            } => vec![
                text("program", program),
                ("shell", Arg::Str(go_text::quote(shell))),
                text("known", known),
            ],
            FailClosed::ConfigUnloaded { program, why }
            | FailClosed::SubmodulesUnresolved { program, why }
            | FailClosed::LocksUnreadable { program, why }
            | FailClosed::PayloadUnreadable { program, why }
            | FailClosed::PayloadUndecodable { program, why } => {
                vec![text("program", program), text("why", why)]
            }
            FailClosed::UngatedTool {
                program,
                engine,
                tool,
            } => vec![
                text("program", program),
                text("engine", engine),
                ("tool", Arg::Str(go_text::quote(tool))),
            ],
        }
    }
}

/// What the hook says on stderr (never a decision): its notes, in Go's
/// words, each a line of its own.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum HookNote {
    /// A repeat inside the override window was honoured.
    Repeated { program: String },
    /// The confirm-by-repeat state could not be read or kept: what went
    /// wrong, each on a line of its own.
    StateTrouble { program: String, what: String },
    /// An allow reached without analysing the command.
    Unanalyzed { program: String, detail: String },
    /// No rules config was found, so nothing is gated.
    NothingGated { program: String, searched: String },
    /// An older config was written back as the current generation.
    Upgraded {
        program: String,
        path: String,
        generation: String,
        backup: String,
    },
}

impl fmt::Display for HookNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

/// A denial that could not be appended to the denial log: the decision stands.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DenialNotLogged {
    pub detail: String,
}

impl fmt::Display for DenialNotLogged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for DenialNotLogged {
    fn code(&self) -> &str {
        code!("denial-not-logged")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("detail", Arg::Str(self.detail.clone()))]
    }
}

/// `--since` names no time.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UnknownTime {
    pub value: String,
}

impl fmt::Display for UnknownTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UnknownTime {
    fn code(&self) -> &str {
        code!("unknown-time")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("value", Arg::Str(self.value.clone()))]
    }
}

impl Diagnostic for HookNote {
    fn code(&self) -> &str {
        match self {
            HookNote::Repeated { .. } => code!("note-repeated"),
            HookNote::StateTrouble { .. } => code!("note-state-trouble"),
            HookNote::Unanalyzed { .. } => code!("note-unanalyzed"),
            HookNote::NothingGated { .. } => code!("note-nothing-gated"),
            HookNote::Upgraded { .. } => code!("note-upgraded"),
        }
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        let text = |name, value: &String| (name, Arg::Str(value.clone()));
        match self {
            HookNote::Repeated { program } => vec![text("program", program)],
            HookNote::StateTrouble { program, what } => {
                vec![text("program", program), text("what", what)]
            }
            HookNote::Unanalyzed { program, detail } => {
                vec![text("program", program), text("detail", detail)]
            }
            HookNote::NothingGated { program, searched } => {
                vec![text("program", program), text("searched", searched)]
            }
            HookNote::Upgraded {
                program,
                path,
                generation,
                backup,
            } => vec![
                text("program", program),
                text("path", path),
                text("generation", generation),
                text("backup", backup),
            ],
        }
    }
}

/// Why a use case gave no answer: it failed (something broke), or it
/// declined (the state forbids it).
#[derive(Debug)]
pub enum Refused {
    Failed(Box<dyn Diagnostic>),
    Declined(Box<dyn Diagnostic>),
}

/// This crate's en-US messages, its name first.
pub const EN_US: (&str, &str) = (
    env!("CARGO_PKG_NAME"),
    include_str!(concat!(env!("OUT_DIR"), "/en-US.ftl")),
);

/// One value of every diagnostic this crate defines.
#[cfg(any(test, feature = "test-support"))]
pub fn diagnostic_samples() -> Vec<Box<dyn Diagnostic>> {
    let mut samples: Vec<Box<dyn Diagnostic>> = vec![
        Box::new(ConfigInvalid {
            path: "/w/.ltk.yaml".to_string(),
            count: 2,
        }),
        Box::new(UnknownShell {
            value: "fish".to_string(),
        }),
        Box::new(UnknownHostShell {
            value: "/usr/bin/fish".to_string(),
            parsed_as: "bash".to_string(),
        }),
        Box::new(UnsupportedShell {
            shell: command_graph::Shell::Cmd,
        }),
        Box::new(InternalError {
            subject: "git push".to_string(),
            detail: "index out of bounds".to_string(),
            outcome: "ALLOWED".to_string(),
        }),
        Box::new(FailClosed::UnknownEngine {
            program: "ltk".to_string(),
            name: "opencode".to_string(),
        }),
        Box::new(FailClosed::BadShell {
            program: "ltk".to_string(),
            shell: "fish".to_string(),
            known: "sh, bash, zsh, mksh, pwsh, cmd".to_string(),
        }),
        Box::new(FailClosed::ConfigUnloaded {
            program: "ltk".to_string(),
            why: "rule \"a\": id: duplicate rule id".to_string(),
        }),
        Box::new(FailClosed::SubmodulesUnresolved {
            program: "ltk".to_string(),
            why: "read .gitmodules: permission denied".to_string(),
        }),
        Box::new(FailClosed::LocksUnreadable {
            program: "ltk".to_string(),
            why: "the lock file is not a lock record: not a mapping".to_string(),
        }),
        Box::new(FailClosed::PayloadUnreadable {
            program: "ltk".to_string(),
            why: "broken pipe".to_string(),
        }),
        Box::new(FailClosed::PayloadUndecodable {
            program: "ltk".to_string(),
            why: "unexpected end of JSON input".to_string(),
        }),
        Box::new(FailClosed::UngatedTool {
            program: "ltk".to_string(),
            engine: "claude-code".to_string(),
            tool: "SmartEdit".to_string(),
        }),
        Box::new(HookNote::Repeated {
            program: "ltk".to_string(),
        }),
        Box::new(HookNote::StateTrouble {
            program: "ltk".to_string(),
            what: "decode .ltk/state.json: unexpected end of JSON input".to_string(),
        }),
        Box::new(HookNote::Unanalyzed {
            program: "ltk".to_string(),
            detail: "1:6: reached EOF without closing quote".to_string(),
        }),
        Box::new(HookNote::NothingGated {
            program: "ltk".to_string(),
            searched: ".ltk/config.yaml, .ltk.yaml".to_string(),
        }),
        Box::new(HookNote::Upgraded {
            program: "ltk".to_string(),
            path: ".ltk.yaml".to_string(),
            generation: "1".to_string(),
            backup: ".ltk.yaml.pre-0".to_string(),
        }),
        Box::new(DenialNotLogged {
            detail: "permission denied".to_string(),
        }),
        Box::new(UnknownTime {
            value: "yesterday".to_string(),
        }),
    ];
    samples.extend(crate::diagnostics::manage_samples());
    samples
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
