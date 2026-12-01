//! `evaluate`, for a hook host's adapter: the payload its adapter reads is
//! decided as `check` decides a command or a file edit, and answered as the
//! host's protocol reads an answer. Every way of not deciding is a denial in
//! that protocol: a hook that fails is read by a host as an allow, so none
//! may fail.

use guard_ports::{HookAdapter, HookOutput};

use crate::check::Wiring;

/// What `evaluate` is asked besides the payload.
#[derive(Copy, Clone, Debug, Default)]
pub struct HookCall<'a> {
    /// `--config`: the file to read, else the nearest is searched for.
    pub config: Option<&'a str>,
    /// `--shell`, as written.
    pub shell: Option<&'a str>,
}

/// The answer to the payload `input` of `adapter`'s host.
pub fn evaluate_hook(
    _adapter: &dyn HookAdapter,
    _input: &[u8],
    _call: HookCall<'_>,
    _wiring: &Wiring<'_>,
) -> HookOutput {
    todo!()
}

#[cfg(test)]
#[path = "hook.test.rs"]
mod tests;
