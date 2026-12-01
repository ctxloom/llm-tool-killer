//! The store held to Go's `state` package: its bytes, its reading, and the
//! two directions of Go's `race_test.go`, each interleaving FORCED (a run
//! holds the lock inside its step until the test lets go; the other proves
//! it is waiting for the lock before it does), so nothing is slept on and
//! nothing is hoped for.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

use confirm_policy::Band;
use file_system::{Fs, Rooted};
use guard_ports::{Change, ConfirmStore};
use os::Mode;

use super::{format, FsConfirmStore, Pending};

/// How long a forced interleaving may take to be reached before the test
/// calls it failed: not an ordering mechanism (every step is waited for by
/// message), only what turns a missing step into a failure, never a hang.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

fn band(not_before: i64, expiry: i64) -> Band {
    Band { not_before, expiry }
}

fn path() -> PathBuf {
    os::fixture("/p/.ltk/state.json")
}

fn machine() -> Rooted {
    let fs = Rooted::temp().expect("a temporary machine");
    fs.create_dir_all(path().parent().expect("a directory"), Mode::DIR)
        .expect("the directory");
    fs
}

fn on_disk(fs: &Rooted) -> Option<String> {
    fs.read_to_string(&path()).ok()
}

/// Arms `key` at `now` for a window of `window`, no delay.
fn arm(store: &dyn ConfirmStore, key: &str, now: i64, window: i64) -> usize {
    store
        .transact(key, now, &mut |_| Change::Set(Band::arm(now, 0, window)))
        .len()
}

// ---- the file's bytes ----------------------------------------------------

// Bytes recorded from Go ltk 0.7 (scripts/go-evaluate-record.py).
#[test]
fn test_the_bytes_are_what_go_writes() {
    let mut pending = Pending::new();
    assert_eq!(format::write(&pending), "{\n  \"pending\": {}\n}");
    pending.insert(
        "rm -rf build".to_string(),
        band(1_796_113_479, 1_796_113_509),
    );
    assert_eq!(
        format::write(&pending),
        "{\n  \"pending\": {\n    \"rm -rf build\": {\n      \"not_before\": 1796113479,\n      \"expiry\": 1796113509\n    }\n  }\n}"
    );
    // Keys in order, whatever the order they were armed in; the characters
    // encoding/json escapes (`<`, `>`, `&`) escaped.
    let mut pending = Pending::new();
    for key in ["rm -rf zzz", "rm -rf aaa", "rm -rf a<b>&c", "rm -rf mmm"] {
        pending.insert(key.to_string(), band(1, 2));
    }
    let text = format::write(&pending);
    let order: Vec<&str> = text.lines().filter(|l| l.starts_with("    \"")).collect();
    assert_eq!(
        order,
        [
            "    \"rm -rf a\\u003cb\\u003e\\u0026c\": {",
            "    \"rm -rf aaa\": {",
            "    \"rm -rf mmm\": {",
            "    \"rm -rf zzz\": {",
        ]
    );
    assert!(!text.ends_with('\n'), "Go writes no final newline");
}

// Go's decoder: a key matches its field in any case, null leaves a field,
// an unknown key is ignored, a missing field is 0, null entries are zero
// ones, and a number that is no int64 refuses the whole file.
#[test]
fn test_the_file_is_read_as_gos_decoder_reads_it() {
    let read = |text: &str| format::read(text);
    let one = |nb, exp| {
        let mut p = Pending::new();
        p.insert("a".to_string(), band(nb, exp));
        p
    };
    assert_eq!(read("{}"), Ok(Pending::new()));
    assert_eq!(read("null"), Ok(Pending::new()));
    assert_eq!(read(r#"{"pending":null}"#), Ok(Pending::new()));
    assert_eq!(
        read(r#"{"pending":{"a":{"not_before":1,"expiry":9}}}"#),
        Ok(one(1, 9))
    );
    assert_eq!(
        read(r#"{"Pending":{"a":{"NOT_BEFORE":1,"Expiry":9}}}"#),
        Ok(one(1, 9))
    );
    assert_eq!(read(r#"{"pending":{"a":{}}}"#), Ok(one(0, 0)));
    assert_eq!(read(r#"{"pending":{"a":null}}"#), Ok(one(0, 0)));
    assert_eq!(
        read(r#"{"pending":{"a":{"not_before":1,"expiry":9,"extra":true}},"other":1}"#),
        Ok(one(1, 9))
    );
    assert_eq!(
        read(r#"{"pending":{"a":{"not_before":1,"expiry":2},"a":{"not_before":3,"expiry":4}}}"#),
        Ok(one(3, 4)),
        "a later duplicate overwrites"
    );
    assert_eq!(
        read(r#"{"pending":{"a":{"not_before":-1,"expiry":-2}}}"#),
        Ok(one(-1, -2))
    );
    for refused in [
        "",
        "garbage",
        "[]",
        "\"x\"",
        r#"{"pending":[1]}"#,
        r#"{"pending":{"a":5}}"#,
        r#"{"pending":{"a":{"not_before":1.5,"expiry":9}}}"#,
        r#"{"pending":{"a":{"not_before":1.0,"expiry":9}}}"#,
        r#"{"pending":{"a":{"not_before":"1","expiry":9}}}"#,
        r#"{"pending":{"a":{"not_before":9223372036854775808,"expiry":1}}}"#,
        r#"{"pending":{}} x"#,
        r#"{"pending":{"git push --force":{"not_before":1700000000,"expiry":179"#,
    ] {
        assert!(read(refused).is_err(), "{refused:?}");
    }
}

// ---- the store ---------------------------------------------------------------

#[test]
fn test_an_arm_is_written_and_a_consume_clears_it() {
    let fs = machine();
    let store = FsConfirmStore::new(&fs, path());
    assert_eq!(
        arm(&store, "go test", 100, 30),
        0,
        "a first run is no trouble"
    );
    assert_eq!(
        on_disk(&fs).as_deref(),
        Some("{\n  \"pending\": {\n    \"go test\": {\n      \"not_before\": 100,\n      \"expiry\": 130\n    }\n  }\n}")
    );
    let mut seen = None;
    let troubles = store.transact("go test", 101, &mut |held| {
        seen = held;
        Change::Clear
    });
    assert!(troubles.is_empty());
    assert_eq!(seen, Some(band(100, 130)));
    assert_eq!(on_disk(&fs).as_deref(), Some("{\n  \"pending\": {}\n}"));
}

// A step that keeps what is there writes nothing, not even the file.
#[test]
fn test_a_kept_entry_writes_nothing() {
    let fs = machine();
    let store = FsConfirmStore::new(&fs, path());
    let troubles = store.transact("k", 100, &mut |held| {
        assert_eq!(held, None);
        Change::Keep
    });
    assert!(troubles.is_empty());
    // Taking the lock makes an empty file; nothing is written to it.
    assert_eq!(
        on_disk(&fs).unwrap_or_default(),
        "",
        "nothing was armed, so nothing is written"
    );
    arm(&store, "k", 100, 30);
    let before = on_disk(&fs);
    store.transact("k", 101, &mut |_| Change::Keep);
    assert_eq!(on_disk(&fs), before);
}

// One entry is merged into what is there; the others are kept, and what has
// expired is pruned on a write.
#[test]
fn test_a_write_merges_one_entry_and_prunes_the_expired() {
    let fs = machine();
    fs.write_atomic(
        &path(),
        br#"{"pending":{"live":{"not_before":0,"expiry":500},"old":{"not_before":0,"expiry":50}}}"#,
        file_system::Perms::Exact(Mode::FILE),
    )
    .expect("a seeded state");
    let store = FsConfirmStore::new(&fs, path());
    arm(&store, "new", 100, 30);
    let text = on_disk(&fs).expect("the state");
    assert!(text.contains("\"live\""), "{text}");
    assert!(text.contains("\"new\""), "{text}");
    assert!(
        !text.contains("\"old\""),
        "an expired entry is pruned: {text}"
    );
}

// A file that does not decode loses every override in it; the decision is
// untouched (the step runs, seeing none) and the loss is said.
#[test]
fn test_a_corrupt_file_is_said_and_replaced_without_changing_the_step() {
    let fs = machine();
    fs.write_atomic(&path(), b"garbage", file_system::Perms::Exact(Mode::FILE))
        .expect("a corrupt state");
    let store = FsConfirmStore::new(&fs, path());
    let mut seen = Some(band(9, 9));
    let troubles = store.transact("k", 100, &mut |held| {
        seen = held;
        Change::Set(Band::arm(100, 0, 30))
    });
    assert_eq!(seen, None);
    assert_eq!(troubles.len(), 1);
    assert_eq!(troubles[0].code(), "confirm-store-corrupt");
    assert!(on_disk(&fs).expect("replaced").contains("\"k\""));
}

// A state file that is no file (a directory stands in its place) cannot be
// locked: the step still runs once, with nothing held, and the failure is
// said; nothing is written.
#[test]
fn test_a_state_that_is_no_file_is_said_and_the_step_ran() {
    let fs = machine();
    fs.create_dir_all(&path(), Mode::DIR).expect("a directory");
    let store = FsConfirmStore::new(&fs, path());
    let mut ran = 0;
    let troubles = store.transact("k", 100, &mut |held| {
        ran += 1;
        assert_eq!(held, None);
        Change::Set(Band::arm(100, 0, 30))
    });
    assert_eq!(ran, 1);
    let codes: Vec<&str> = troubles.iter().map(|t| t.code()).collect();
    assert_eq!(codes, ["confirm-store-unlocked"]);
}

// A lock that cannot be had leaves the store alone, the step run once with
// nothing held, and the failure said.
#[test]
fn test_a_lock_that_cannot_be_taken_is_said_and_the_step_ran() {
    let fs = machine();
    let giving_up: super::Pause = Arc::new(|| {
        Err(file_lock::LockError::Timeout {
            path: "state.json.lock".to_string(),
            waited_ms: 0,
        })
    });
    let held_elsewhere = FsConfirmStore::new(&fs, path());
    // Another run holds the lock for the whole of this one.
    let (in_step, in_step_rx) = channel();
    let (release, release_rx) = channel::<()>();
    let release_rx = Mutex::new(release_rx);
    std::thread::scope(|scope| {
        let holder = scope.spawn(|| {
            let troubles = held_elsewhere.transact("x", 100, &mut |_| {
                in_step.send(()).expect("announced");
                release_rx
                    .lock()
                    .expect("release")
                    .recv_timeout(PATIENCE)
                    .expect("released");
                Change::Keep
            });
            assert!(troubles.is_empty());
        });
        in_step_rx
            .recv_timeout(PATIENCE)
            .expect("the holder is in its step");
        let store = FsConfirmStore::new(&fs, path()).pausing(giving_up);
        let mut seen = Some(band(1, 1));
        let troubles = store.transact("k", 100, &mut |held| {
            seen = held;
            Change::Keep
        });
        assert_eq!(seen, None);
        assert_eq!(troubles.len(), 1);
        assert_eq!(troubles[0].code(), "confirm-store-unlocked");
        release.send(()).expect("let go");
        holder.join().expect("the holder");
    });
}

// ---- Go's race_test.go, both directions, forced ----------------------------

/// A pause that says the run is waiting for the lock, then waits to be let
/// go: the interleaving is the test's, not the scheduler's.
fn waiting_for(said: std::sync::mpsc::Sender<()>, resume: Receiver<()>) -> super::Pause {
    let resume = Mutex::new(resume);
    Arc::new(move || {
        said.send(()).expect("said");
        resume
            .lock()
            .expect("resume")
            .recv_timeout(PATIENCE)
            .expect("resumed");
        Ok(())
    })
}

// Go's UNSAFE direction (TestLostClearResurrectsASpentOverride): an
// unrelated denial that read the store before an override was spent wrote
// its whole map back and resurrected it, so the next repeat was allowed with
// no fresh denial. Here the unrelated run holds the lock across its
// snapshot and write; the consumer is proved to be waiting for it, and runs
// after: it sees the override (and the unrelated arm), spends it, and
// nothing brings it back.
#[test]
fn test_a_spent_override_is_not_resurrected_by_an_unrelated_denial() {
    let fs = machine();
    let seeded = FsConfirmStore::new(&fs, path());
    arm(&seeded, "git push --force", 100, 30);
    assert!(on_disk(&fs).expect("armed").contains("git push --force"));

    let (in_step, in_step_rx) = channel();
    let (go, go_rx) = channel::<()>();
    let go_rx = Mutex::new(go_rx);
    let (waiting, waiting_rx) = channel();
    let (resume, resume_rx) = channel();
    let unrelated = FsConfirmStore::new(&fs, path());
    let consumer = FsConfirmStore::new(&fs, path()).pausing(waiting_for(waiting, resume_rx));

    let mut consumed = None;
    std::thread::scope(|scope| {
        let denial = scope.spawn(|| {
            let troubles = unrelated.transact("go test ./...", 101, &mut |held| {
                assert_eq!(held, None);
                in_step.send(()).expect("in its step");
                go_rx
                    .lock()
                    .expect("go")
                    .recv_timeout(PATIENCE)
                    .expect("let go");
                Change::Set(Band::arm(101, 0, 30))
            });
            assert!(troubles.is_empty());
        });
        // The unrelated run holds the lock, its snapshot holding the override.
        in_step_rx
            .recv_timeout(PATIENCE)
            .expect("the unrelated run is in its step");
        let spending = scope.spawn(|| {
            let troubles = consumer.transact("git push --force", 102, &mut |held| {
                consumed = held;
                Change::Clear
            });
            assert!(troubles.is_empty());
        });
        // The consumer is proved to be waiting for the lock...
        waiting_rx
            .recv_timeout(PATIENCE)
            .expect("the consumer is waiting");
        // ...while the unrelated run finishes whole.
        go.send(()).expect("go");
        denial.join().expect("the denial");
        resume.send(()).expect("resume");
        spending.join().expect("the consumer");
    });

    assert_eq!(
        consumed,
        Some(band(100, 130)),
        "the consumer saw the override the unrelated run had not touched"
    );
    let text = on_disk(&fs).expect("the state");
    assert!(
        !text.contains("git push --force"),
        "the spent override is not resurrected: {text}"
    );
    assert!(
        text.contains("go test ./..."),
        "the unrelated arm stays: {text}"
    );
}

// Go's SAFE direction (TestLostArmFailsSafe): a lost arm cost only a repeat
// denial. Here none is lost: both runs' arms are in the file.
#[test]
fn test_two_arms_at_once_both_survive() {
    let fs = machine();
    let (in_step, in_step_rx) = channel();
    let (go, go_rx) = channel::<()>();
    let go_rx = Mutex::new(go_rx);
    let (waiting, waiting_rx) = channel();
    let (resume, resume_rx) = channel();
    let first = FsConfirmStore::new(&fs, path());
    let second = FsConfirmStore::new(&fs, path()).pausing(waiting_for(waiting, resume_rx));
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            let troubles = first.transact("git push --force", 100, &mut |_| {
                in_step.send(()).expect("in its step");
                go_rx
                    .lock()
                    .expect("go")
                    .recv_timeout(PATIENCE)
                    .expect("let go");
                Change::Set(Band::arm(100, 0, 30))
            });
            assert!(troubles.is_empty());
        });
        in_step_rx
            .recv_timeout(PATIENCE)
            .expect("the first run is in its step");
        let b = scope.spawn(|| assert_eq!(arm(&second, "rm -rf /", 100, 30), 0));
        waiting_rx
            .recv_timeout(PATIENCE)
            .expect("the second run is waiting");
        go.send(()).expect("go");
        a.join().expect("the first");
        resume.send(()).expect("resume");
        b.join().expect("the second");
    });
    let text = on_disk(&fs).expect("the state");
    assert!(text.contains("git push --force"), "{text}");
    assert!(text.contains("rm -rf /"), "{text}");
}

// Concurrent repeats of one command: each read "armed and ready" before any
// cleared in Go, so one confirmation admitted several runs. Under the lock
// exactly one consumes; the other finds nothing held and arms afresh.
#[test]
fn test_one_confirmation_admits_one_run() {
    let fs = machine();
    arm(&FsConfirmStore::new(&fs, path()), "go test", 100, 30);
    let (in_step, in_step_rx) = channel();
    let (go, go_rx) = channel::<()>();
    let go_rx = Mutex::new(go_rx);
    let (waiting, waiting_rx) = channel();
    let (resume, resume_rx) = channel();
    let first = FsConfirmStore::new(&fs, path());
    let second = FsConfirmStore::new(&fs, path()).pausing(waiting_for(waiting, resume_rx));
    let (mut a_saw, mut b_saw) = (None, None);
    std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            let troubles = first.transact("go test", 101, &mut |held| {
                a_saw = held;
                in_step.send(()).expect("in its step");
                go_rx
                    .lock()
                    .expect("go")
                    .recv_timeout(PATIENCE)
                    .expect("let go");
                Change::Clear
            });
            assert!(troubles.is_empty());
        });
        in_step_rx
            .recv_timeout(PATIENCE)
            .expect("the first run is in its step");
        let b = scope.spawn(|| {
            let troubles = second.transact("go test", 101, &mut |held| {
                b_saw = held;
                Change::Set(Band::arm(101, 0, 30))
            });
            assert!(troubles.is_empty());
        });
        waiting_rx
            .recv_timeout(PATIENCE)
            .expect("the second run is waiting");
        go.send(()).expect("go");
        a.join().expect("the first");
        resume.send(()).expect("resume");
        b.join().expect("the second");
    });
    assert_eq!(a_saw, Some(band(100, 130)), "the first run is admitted");
    assert_eq!(b_saw, None, "the second finds the confirmation spent");
}

// An ordinary run that arms nothing leaves no lock file and no state: the
// lock is taken only when the policy asks the store.
#[test]
fn test_nothing_is_created_until_a_transaction_asks() {
    let fs = machine();
    let _store = FsConfirmStore::new(&fs, path());
    let entries = fs
        .read_dir(path().parent().expect("a directory"))
        .expect("the directory");
    assert!(entries.is_empty());
}
