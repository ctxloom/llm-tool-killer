//! The guard's use cases: Decide, Check, Gate, Install and Uninstall.
//!
//! A skeleton of S0 (ltk-rs-port.plan.md §3.2): its slice brings its code.
//! The config's two answers come first: what the rules are ([`show`]) and
//! what is wrong with them ([`validate`]), each a serde type with a JSON
//! Schema committed beside it ([`schema`]).

mod answers;
mod check;
mod decide;
mod error;
mod evaluate;
pub mod schema;
#[cfg(any(test, feature = "test-support"))]
mod schema_check;
mod shellenv;

pub use answers::{
    show, validate, Defaults, GenerationAnswer, Match, Problem, Rule, Show, SpanAnswer,
    UpgradedAnswer, Validate, FORMAT,
};
pub use check::{check, Check, CheckRequest, Checked, Warning, Wiring};
pub use decide::{Decider, Force, Target, Verdict};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{
    ConfigInvalid, FailClosed, HookNote, InternalError, NoFrontend, Refused, UnknownHostShell,
    UnknownShell, EN_US,
};
pub use evaluate::{state_path, Hook, HookOutput, HookRequest};
pub use shellenv::shell_from_path;
