//! The guard's use cases: Decide, Check, Gate, Install and Uninstall.
//!
//! A skeleton of S0 (ltk-rs-port.plan.md §3.2): its slice brings its code.
//! The config's two answers come first: what the rules are ([`show`]) and
//! what is wrong with them ([`validate`]), each a serde type with a JSON
//! Schema committed beside it ([`schema`]).

mod answers;
mod error;
pub mod schema;
#[cfg(any(test, feature = "test-support"))]
mod schema_check;

pub use answers::{
    show, validate, Defaults, Match, Problem, Rule, Show, SpanAnswer, Validate, FORMAT,
};
#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{ConfigInvalid, Refused, EN_US};
