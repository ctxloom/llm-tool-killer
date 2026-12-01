//! The guard's use cases: Decide, Check, Gate, Install and Uninstall.
//!
//! `manage install` and `manage uninstall` are here (S7).
//! The config's two answers come first: what the rules are ([`show`]) and
//! what is wrong with them ([`validate`]), each a serde type with a JSON
//! Schema committed beside it ([`schema`]).

mod answers;
mod check;
mod decide;
mod diagnostics;
mod error;
mod frontends;
mod hook;
mod manage;
pub mod schema;
#[cfg(any(test, feature = "test-support"))]
mod schema_check;
mod shellenv;
mod status;

pub use answers::{
    show, validate, Defaults, EditAnswer, GenerationAnswer, Match, Problem, Rule, Show, SpanAnswer,
    UpgradedAnswer, Validate, FORMAT,
};
pub use check::{check, Check, CheckRequest, Checked, Warning, Wiring};
pub use decide::{Decider, Force, Target, Verdict};
pub use diagnostics::{ManageError, Notice};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{
    ConfigInvalid, InternalError, Refused, UngatedTool, UnknownHostShell, UnknownShell,
    UnsupportedShell, EN_US,
};
pub use frontends::{Expansion, Frontends, MAX_WRAP_DEPTH};
pub use hook::{evaluate_hook, HookCall};
pub use manage::{install, uninstall, Action, Existing, Request, Scope, Services, Starter, Write};
pub use shellenv::shell_from_path;
pub use status::{status, EngineStatus, FileScope, Status, FORMAT as STATUS_FORMAT};
