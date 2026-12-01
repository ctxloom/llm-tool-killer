//! The policy held to Go's `state/confirm_test.go`, its decision and its
//! words, over an injected clock (unix seconds): nothing sleeps.

use super::{arm_reason, judge, key_of, too_early_reason, Band, Repeat};

const T0: i64 = 1_000_000;

#[test]
fn test_an_arm_is_the_band_from_now_plus_delay_to_now_plus_window() {
    let band = Band::arm(T0, 10, 30);
    assert_eq!(band.not_before, T0 + 10);
    assert_eq!(band.expiry, T0 + 30);
    // No delay: the band opens at once.
    assert_eq!(Band::arm(T0, 0, 30).not_before, T0);
}

#[test]
fn test_the_band_is_open_from_not_before_and_closed_at_expiry() {
    let band = Band::arm(T0, 10, 30);
    assert!(band.live(T0));
    assert!(!band.consumable(T0 + 9));
    assert!(band.consumable(T0 + 10));
    assert!(band.consumable(T0 + 29));
    assert!(!band.live(T0 + 30), "the window closes at its expiry");
    assert!(!band.consumable(T0 + 30));
    assert_eq!(band.remaining_delay(T0 + 4), 6);
    assert_eq!(band.remaining_delay(T0 + 10), 0);
    assert_eq!(band.remaining_delay(T0 + 11), 0);
}

// The first denial of a call arms; with no delay an immediate repeat is
// honoured and spends the band.
#[test]
fn test_without_a_delay_the_first_denial_arms_and_a_repeat_consumes() {
    assert_eq!(
        judge(None, T0, 0, 30),
        Repeat::Arm(Band {
            not_before: T0,
            expiry: T0 + 30
        })
    );
    let held = Band::arm(T0, 0, 30);
    assert_eq!(judge(Some(held), T0 + 1, 0, 30), Repeat::Consume);
}

// With a delay: a repeat inside it is rebuked (the band is the one held, so
// the timer is not reset), a repeat after it inside the window is honoured.
#[test]
fn test_a_repeat_inside_the_delay_is_too_early_and_one_after_it_consumes() {
    let held = Band::arm(T0, 10, 30);
    assert_eq!(
        judge(Some(held), T0 + 2, 10, 30),
        Repeat::TooEarly { remaining: 8 }
    );
    assert_eq!(judge(Some(held), T0 + 15, 10, 30), Repeat::Consume);
}

// A band whose window has closed is as good as none: arm afresh.
#[test]
fn test_an_expired_band_arms_again() {
    let held = Band::arm(T0, 0, 30);
    assert_eq!(
        judge(Some(held), T0 + 30, 0, 30),
        Repeat::Arm(Band::arm(T0 + 30, 0, 30))
    );
    assert_eq!(
        judge(Some(held), T0 + 500, 0, 30),
        Repeat::Arm(Band::arm(T0 + 500, 0, 30))
    );
}

// The key is what the agent repeats: the command, trimmed, or the file path
// of an edit.
#[test]
fn test_the_key_is_the_trimmed_command_or_edit_colon_the_path() {
    assert_eq!(key_of("  go test ./...\n", ""), "go test ./...");
    assert_eq!(key_of("", "/p/vendor/x.go"), "edit:/p/vendor/x.go");
    // A file path wins over a command, as Go's key does.
    assert_eq!(key_of("ignored", "/p/a"), "edit:/p/a");
}

#[test]
fn test_the_arm_text_promises_the_repeat_it_will_honour() {
    let with = arm_reason("use just test\n\n", 10, 30);
    assert!(
        with.starts_with("use just test\n\nSTOP and re-evaluate."),
        "{with}"
    );
    assert!(with.ends_with(
        " If that is truly the case, wait at least 10s, then run the exact same command again (within 30s) to proceed."
    ));
    let without = arm_reason("use just test", 0, 30);
    assert!(without.ends_with(
        " If that is truly the case, run the exact same command again within 30s to proceed."
    ));
    assert!(!without.contains("wait at least"));
}

// The two rebukes are distinguishable, and the second carries how much
// longer to wait: the arm's promise is what a repeat is measured against.
#[test]
fn test_the_two_rebukes_differ_and_the_early_one_names_the_wait() {
    let arm = arm_reason("denied", 30, 60);
    let early = too_early_reason("denied", 25);
    assert_ne!(arm, early);
    assert!(
        early.starts_with("denied\n\nYou repeated this almost immediately"),
        "{early}"
    );
    assert!(early.contains("wait 25s more"));
    assert!(arm.contains("run the exact same command again"));
}
