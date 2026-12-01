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
    pub fn arm(now: i64, delay: i64, window: i64) -> Band {
        Band {
            not_before: now.saturating_add(delay),
            expiry: now.saturating_add(window),
        }
    }

    /// The window has not closed: the override exists, whether or not its
    /// delay has elapsed.
    pub fn live(self, now: i64) -> bool {
        now < self.expiry
    }

    /// The repeat may be honoured now: the delay has elapsed and the window
    /// has not closed.
    pub fn consumable(self, now: i64) -> bool {
        now >= self.not_before && self.live(now)
    }

    /// Seconds before the band opens, 0 once it has.
    pub fn remaining_delay(self, now: i64) -> i64 {
        if now >= self.not_before {
            0
        } else {
            self.not_before - now
        }
    }
}

/// What a repeat of a denied call means.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Repeat {
    /// The first denial, or the last arm expired: arm this band and explain.
    Arm(Band),
    /// Inside the delay: refuse harder, keep the held band (the timer is not
    /// reset and nothing is written).
    TooEarly { remaining: i64 },
    /// In the band: allow, and spend it.
    Consume,
}

/// What a repeat at `now` means given the band `held` for its key, under a
/// rule whose delay and window are `delay` and `window` seconds.
pub fn judge(held: Option<Band>, now: i64, delay: i64, window: i64) -> Repeat {
    match held {
        Some(band) if band.live(now) => {
            if band.consumable(now) {
                Repeat::Consume
            } else {
                Repeat::TooEarly {
                    remaining: band.remaining_delay(now),
                }
            }
        }
        _ => Repeat::Arm(Band::arm(now, delay, window)),
    }
}

/// The key a call is held under: the command, trimmed, or `edit:<path>` for
/// a file edit.
pub fn key_of(command: &str, file_path: &str) -> String {
    if file_path.is_empty() {
        command.trim().to_string()
    } else {
        format!("edit:{file_path}").trim().to_string()
    }
}

/// A fresh denial with the override instructions appended. The tone is
/// deliberately discouraging: a repeat is a logged, intentional escape hatch,
/// not a retry button, and the agent should prefer the suggested
/// alternative.
pub fn arm_reason(reason: &str, delay: i64, window: i64) -> String {
    let base = reason.trim_end_matches('\n');
    let lead = "\n\nSTOP and re-evaluate. The user has set this rule because they do NOT want this run \u{2014} they want you to use the suggested alternative above. Switch to it. Do not just re-run this to push past the rule: a repeat is a deliberate, logged override, not a retry button. The ONLY valid reason to override is that the alternative genuinely cannot do what you need \u{2014} not that it is slower or less convenient.";
    if delay > 0 {
        format!("{base}{lead} If that is truly the case, wait at least {delay}s, then run the exact same command again (within {window}s) to proceed.")
    } else {
        format!("{base}{lead} If that is truly the case, run the exact same command again within {window}s to proceed.")
    }
}

/// The rebuke of a repeat made before the delay elapsed.
pub fn too_early_reason(reason: &str, remaining: i64) -> String {
    let base = reason.trim_end_matches('\n');
    format!("{base}\n\nYou repeated this almost immediately instead of following the guidance \u{2014} that is exactly the reflexive bypass this rule guards against. Stop and use the suggested alternative. If you genuinely have a reason to override, wait {remaining}s more, then run the exact same command again.")
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
