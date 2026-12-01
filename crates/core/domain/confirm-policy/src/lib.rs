//! Confirm-by-repeat: a denial a rule marks confirmable is lifted when the
//! agent repeats the same command (or the same file edit) inside a band the
//! first denial armed. This crate is the policy alone: from the band held
//! (if any) to what a repeat means, and the words the agent is told it in.
//! It reads no clock and no file; the store is a port, the clock injected.
//!
//! The band is `[not_before, expiry]` in unix seconds: `not_before` enforces
//! a minimum wait (the rule's delay), `expiry` closes the window. A repeat
//! inside the delay is rebuked and does NOT reset the timer; a repeat in the
//! band is allowed and spends the band; an expired band arms afresh.
//!
//! This is an escape hatch, not a security control: a determined agent can
//! simply repeat the command. The delay raises the cost of a reflexive
//! bypass, it does not prevent a determined one. Rules marked inviolate are
//! never armed, so repeating them never helps.

/// An armed override: the repeat is honoured only in
/// `[not_before, expiry]` (unix seconds). With no delay `not_before` is the
/// arming time.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Band {
    pub not_before: i64,
    pub expiry: i64,
}

impl Band {
    /// The band an arm at `now` makes: `[now + delay, now + window]`.
    pub fn arm(_now: i64, _delay: i64, _window: i64) -> Band {
        Band {
            not_before: 0,
            expiry: 0,
        }
    }

    /// The window has not closed.
    pub fn live(self, _now: i64) -> bool {
        false
    }

    /// The repeat may be honoured now.
    pub fn consumable(self, _now: i64) -> bool {
        false
    }

    /// Seconds before the band opens, 0 once it has.
    pub fn remaining_delay(self, _now: i64) -> i64 {
        0
    }
}

/// What a repeat of a denied call means.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Repeat {
    /// The first denial, or the last arm expired: arm this band and explain.
    Arm(Band),
    /// Inside the delay: refuse harder, keep the held band.
    TooEarly { remaining: i64 },
    /// In the band: allow, and spend it.
    Consume,
}

/// What a repeat at `now` means given the band `held` for its key.
pub fn judge(_held: Option<Band>, _now: i64, _delay: i64, _window: i64) -> Repeat {
    Repeat::Consume
}

/// The key a call is held under.
pub fn key_of(_command: &str, _file_path: &str) -> String {
    String::new()
}

/// A fresh denial with the override instructions appended.
pub fn arm_reason(reason: &str, _delay: i64, _window: i64) -> String {
    reason.to_string()
}

/// The rebuke of a repeat made before the delay elapsed.
pub fn too_early_reason(reason: &str, _remaining: i64) -> String {
    reason.to_string()
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
