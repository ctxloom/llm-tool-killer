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

impl Diagnostic for UnsupportedShell {
    fn code(&self) -> &str {
        code!("unsupported-shell")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![("shell", Arg::Str(self.shell.name().to_string()))]
    }
}

/// A call that reached the hook but that the host's adapter cannot read: no
/// rule can be evaluated against it, so it is denied rather than let through
/// unchecked.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct UngatedTool {
    pub engine: String,
    pub tool: String,
}

impl fmt::Display for UngatedTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        coded_diagnostic::display(self, f)
    }
}

impl Diagnostic for UngatedTool {
    fn code(&self) -> &str {
        code!("ungated-tool")
    }

    fn args(&self) -> Vec<(&str, Arg)> {
        vec![
            ("program", Arg::Str("ltk".to_string())),
            ("engine", Arg::Str(self.engine.clone())),
            ("tool", Arg::Str(go_text::quote(&self.tool))),
        ]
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
    ];
    samples.push(Box::new(DenialNotLogged {
        detail: "permission denied".to_string(),
    }));
    samples.push(Box::new(UnknownTime {
        value: "yesterday".to_string(),
    }));
    samples.push(Box::new(UngatedTool {
        engine: "opencode".to_string(),
        tool: "webfetch".to_string(),
    }));
    samples.extend(crate::diagnostics::manage_samples());
    samples
}

#[cfg(test)]
#[path = "error.test.rs"]
mod tests;
