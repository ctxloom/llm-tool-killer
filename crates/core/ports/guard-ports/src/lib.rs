//! The guard's ports: frontends, the rules source, submodules, the confirm store, the clock, the environment and the hook installer.
//!
//! A skeleton of S0 (ltk-rs-port.plan.md §3.2): its slice brings its code.
//! The rules source's inspection port ([`config`]) is the first.

pub mod config;
