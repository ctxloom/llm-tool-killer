//! bash's own parser as an extra oracle (Linux, bash 5.2.37 and the spike's
//! `ltk_ast.so`, named by LTK_AST_SO): whether bash parses each corpus
//! command line is held against whether this frontend lowers it. Skipped,
//! and said, when the object or its bash is absent.

use std::io::Write;
use std::process::{Command, Stdio};

use command_graph::Shell;

use crate::testing::{case_sources, lower};

/// bash's verdicts on `sources`, in order, or why it cannot be asked.
fn bash_parses(so: &str, sources: &[String]) -> Result<Vec<bool>, String> {
    let mut child = Command::new("bash")
        // extglob on: this frontend reads the extended patterns, as Go does.
        .args(["--norc", "--noprofile", "-O", "extglob", "-c"])
        .arg(format!("enable -f '{so}' ltk_ast && ltk_ast -s"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut stdin = child.stdin.take().expect("stdin");
    let frames: Vec<u8> = sources
        .iter()
        .flat_map(|s| format!("{}\n{s}", s.len()).into_bytes())
        .collect();
    let writer = std::thread::spawn(move || stdin.write_all(&frames));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    writer
        .join()
        .expect("the writer")
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout);
    let verdicts: Vec<bool> = text
        .lines()
        .map(|l| l.starts_with("{\"ok\":true"))
        .collect();
    if verdicts.len() != sources.len() {
        return Err(format!(
            "{} answers for {} frames: {}",
            verdicts.len(),
            sources.len(),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(verdicts)
}

/// The command lines bash and this frontend answer differently, each with
/// why; any other disagreement is a finding.
const KNOWN: [(&str, &str); 5] = [
    ("00${}0", "bash parses it; brush refuses an empty parameter expansion (observed, brush 0.4.0)"),
    ("<(> f)", "bash parses it; brush refuses a process substitution holding only a redirect (observed)"),
    ("((git push --force))", "bash reads the doubled parenthesis as arithmetic; this frontend refuses it so a command cannot hide there (lib.test.rs, arithmetic command)"),
    ("echo ${(U)x}", "bash parses it, failing only when run; brush refuses zsh-style flags at parse time (observed)"),
    ("shopt -s extglob; ls !(*.go)", "bash cannot read the extended pattern before the shopt runs; brush reads it, so this frontend lowers it (observed)"),
];

// Where bash parses a command line this frontend refuses, or the reverse,
// the case is listed in KNOWN with why; any other disagreement is a finding.
#[test]
fn test_bash_and_this_frontend_agree_on_what_parses() {
    let Ok(so) = std::env::var("LTK_AST_SO") else {
        eprintln!("SKIP: LTK_AST_SO is not set");
        return;
    };
    let sources = case_sources();
    let verdicts = match bash_parses(&so, &sources) {
        Ok(v) => v,
        Err(why) => {
            eprintln!("SKIP: bash cannot load the oracle: {why}");
            return;
        }
    };
    let mut disagree = Vec::new();
    for (src, bash) in sources.iter().zip(verdicts) {
        let ours = lower(Shell::Bash, src).is_ok();
        if ours != bash && !KNOWN.iter().any(|(known, _)| known == src) {
            disagree.push(format!("bash {bash}, ours {ours}: {src:?}"));
        }
    }
    assert!(
        disagree.is_empty(),
        "{} differ:\n{}",
        disagree.len(),
        disagree.join("\n")
    );
}
