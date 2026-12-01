//! The real runner against fake interpreters: programs installed on a
//! temporary PATH that stand in for `pwsh` and `powershell`. The deadline is
//! forced, not waited for: the fake outlives it by a margin no scheduler can
//! close, and the run-within tree-kill ends it.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use file_system::{Fs, Perms, Rooted};
use os::{Flavor, Mode};

use super::{ProcessRunner, PARSE_SCRIPT, PARSE_TIMEOUT};
use crate::error::PwshError;
use crate::Runner;

fn runs_scripts() -> bool {
    os::host().flavor() == Flavor::Unix
}

/// A temporary machine with a `/bin`; the host path of that directory.
struct Machine {
    fs: Rooted,
    bin: PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let fs = Rooted::temp().expect("a temporary machine");
        let bin = os::fixture("/bin");
        fs.create_dir_all(&bin, Mode::DIR).expect("a bin");
        Machine { fs, bin }
    }

    /// Installs `name` running `body`; returns its host path.
    fn install(&self, name: &str, body: &str) -> PathBuf {
        fixture_program::install_program(&self.fs, &self.bin.join(name), body)
            .expect("a fake interpreter")
    }

    /// A runner whose PATH is this machine's bin (as the host sees it).
    fn runner(&self, host_bin: &Path) -> ProcessRunner {
        let fs = file_system::Os::new(os::host(), Path::new("/")).expect("the host");
        ProcessRunner::new(
            Box::new(fs),
            vec![(
                OsString::from("PATH"),
                OsString::from(format!("{}:/usr/bin:/bin", host_bin.display())),
            )],
        )
    }
}

fn host_dir(program: &Path) -> PathBuf {
    program.parent().expect("a directory").to_path_buf()
}

const HOSTILE: &str = "rm -rf /tmp/x; echo \"quoted\" `id` $(id)";

// The command line travels in LTK_SRC and never on argv, and the argv is
// Go's: -NoProfile -NonInteractive -NoLogo -Command <the parse script>. The
// fake answers the source it was given, so a mangled environment shows, and
// fails (exit 9) on any argv it should not have.
#[test]
fn test_the_source_travels_in_the_environment_and_the_argv_is_gos() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    m.fs.write_atomic(
        &m.bin.join("expected"),
        PARSE_SCRIPT.as_bytes(),
        Perms::Exact(Mode::FILE),
    )
    .expect("the expected script");
    let body = r#"
dir=$(dirname "$0")
[ "$#" = 5 ] || exit 9
[ "$1" = -NoProfile ] && [ "$2" = -NonInteractive ] && [ "$3" = -NoLogo ] && [ "$4" = -Command ] || exit 9
printf '%s' "$5" | cmp -s - "$dir/expected" || exit 9
for a in "$@"; do
  case "$a" in *rm\ -rf*) exit 9 ;; esac
done
printf '%s' "$LTK_SRC" > "$dir/seen"
printf '{"commands":[],"hasErrors":false}'
"#;
    let program = m.install("pwsh", body);
    let runner = m.runner(&host_dir(&program));
    let out = runner.run(HOSTILE).expect("the fake answers");
    assert_eq!(out, br#"{"commands":[],"hasErrors":false}"#);
    assert_eq!(
        m.fs.read_to_string(&m.bin.join("seen"))
            .expect("what it saw"),
        HOSTILE
    );
}

#[test]
fn test_no_interpreter_on_the_path_is_unavailable() {
    let m = Machine::new();
    let runner = m.runner(&m.fs.root().join("nowhere"));
    assert_eq!(runner.run("x"), Err(PwshError::Unavailable));
}

#[test]
fn test_pwsh_is_preferred_to_powershell_and_powershell_is_the_fallback() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    let ps = m.install("powershell", "printf powershell\n");
    let runner = m.runner(&host_dir(&ps));
    assert_eq!(runner.run("x"), Ok(b"powershell".to_vec()));

    let pwsh = m.install("pwsh", "printf pwsh\n");
    let runner = m.runner(&host_dir(&pwsh));
    assert_eq!(runner.run("x"), Ok(b"pwsh".to_vec()));
}

// The interpreter's lookup is owned by the runner: one built after an
// interpreter appears finds it, while the first keeps its answer. A lookup
// held by the process would freeze the first answer for ever.
#[test]
fn test_the_lookup_is_owned_by_the_runner_not_the_process() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    let bin = m.fs.root().join(m.bin.strip_prefix("/").expect("absolute"));
    let first = m.runner(&bin);
    assert_eq!(first.run("x"), Err(PwshError::Unavailable));
    let pwsh = m.install("pwsh", "printf found\n");
    let second = m.runner(&host_dir(&pwsh));
    assert_eq!(second.run("x"), Ok(b"found".to_vec()));
    // The first runner remembers what it looked up.
    assert_eq!(first.run("x"), Err(PwshError::Unavailable));
}

// A parse that overruns its deadline is told apart from any other kill: the
// process tree is killed at the deadline, and the error names it. The fake
// sleeps far past the deadline, so only the deadline can end it.
#[test]
fn test_a_parse_past_its_deadline_is_a_timeout() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    let pwsh = m.install("pwsh", "sleep 60\n");
    let runner = m
        .runner(&host_dir(&pwsh))
        .within(Duration::from_millis(300));
    assert_eq!(
        runner.run("x"),
        Err(PwshError::TimedOut {
            deadline: "300ms".to_string()
        })
    );
}

#[test]
fn test_the_default_deadline_is_gos_five_seconds() {
    assert_eq!(PARSE_TIMEOUT, Duration::from_secs(5));
}

// Something else killing the interpreter is no timeout.
#[test]
fn test_a_kill_that_is_not_the_deadline_is_an_ordinary_failure() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    let pwsh = m.install("pwsh", "kill -9 $$\n");
    let runner = m.runner(&host_dir(&pwsh));
    assert!(matches!(runner.run("x"), Err(PwshError::RunFailed { .. })));
}

// A failure carries the interpreter's stderr.
#[test]
fn test_a_failing_interpreter_reports_its_stderr() {
    if !runs_scripts() {
        return;
    }
    let m = Machine::new();
    let pwsh = m.install("pwsh", "echo 'Parser.ParseInput blew up' >&2\nexit 7\n");
    let runner = m.runner(&host_dir(&pwsh));
    match runner.run("x") {
        Err(PwshError::RunFailed { detail, stderr }) => {
            assert!(detail.contains('7'), "{detail}");
            assert_eq!(stderr, "Parser.ParseInput blew up");
        }
        other => panic!("{other:?}"),
    }
}
