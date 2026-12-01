//! What runs another command inline, so a rule sees the command that really
//! runs (Go's `frontend/wrap.go`): the wrapper tables, and the functions
//! that read them.
//!
//! - **Interpreter wrappers** (`bash -c STRING`, `eval ...`, `cmd /c ...`,
//!   `pwsh -Command ...`, `env -S STRING`): the inner command is a STRING a
//!   frontend must parse again, in the dialect the wrapper's program
//!   interprets ([`wrapped_command`]).
//! - **Prefix wrappers** (`env`, `timeout`, `nice`, ...): the inner command
//!   is the rest of the argv, a strip not a parse ([`prefix_wrapped`]). The
//!   two tables name disjoint programs, so no command is expanded twice
//!   under two readings of its arguments.
//!
//! Per-wrapper skip rules are best effort and bias toward stripping MORE:
//! an extra unwrap only widens what a deny rule can catch, where
//! under-stripping leaves a real command unseen.

use crate::program::base_name;
use crate::Shell;

/// One interpreter wrapper: which programs it is, the flag whose argument
/// is the inner command, and how that argument is read.
#[derive(Clone, Copy, Debug)]
pub struct InterpreterRule {
    /// Program basenames (lowercased) for wrappers that are not shells.
    pub programs: &'static [&'static str],
    /// The dialects whose interpreter this describes, as
    /// [`Shell::of_shell_path`] resolves a program.
    pub shells: &'static [Shell],
    /// The flag whose argument(s) are the inner command; empty is
    /// eval-style (all the arguments).
    pub flag: &'static str,
    /// The inner command is all the arguments after the flag, joined; else
    /// the single operand after it.
    pub join_rest: bool,
    /// The flag matches case-insensitively (cmd switches, pwsh parameters);
    /// POSIX flags are case-sensitive.
    pub case_fold: bool,
    /// The flag also counts inside a POSIX short-option cluster
    /// (`bash -ec ...` is `bash -e -c ...`).
    pub cluster: bool,
}

const POSIX: &[Shell] = &[Shell::Sh, Shell::Bash, Shell::Zsh, Shell::Mksh];

/// The interpreter wrappers. A shell is identified by the dialect
/// [`Shell::of_shell_path`] resolves its program to, not by a second list
/// of names, so the two cannot drift.
pub const INTERPRETER_RULES: [InterpreterRule; 6] = [
    InterpreterRule {
        programs: &[],
        shells: POSIX,
        flag: "-c",
        join_rest: false,
        case_fold: false,
        cluster: true,
    },
    InterpreterRule {
        programs: &["eval"],
        shells: &[],
        flag: "",
        join_rest: true,
        case_fold: false,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Cmd],
        flag: "/c",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Cmd],
        flag: "/k",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    // PowerShell joins everything after -Command into one command line;
    // -c is its documented shorthand.
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Pwsh],
        flag: "-command",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
    InterpreterRule {
        programs: &[],
        shells: &[Shell::Pwsh],
        flag: "-c",
        join_rest: true,
        case_fold: true,
        cluster: false,
    },
];

/// The programs of the prefix wrappers (Claude Code's own wrapper list, so
/// the two guards agree on what is transparent).
pub const PREFIX_PROGRAMS: [&str; 9] = [
    "env", "command", "setsid", "nohup", "timeout", "nice", "stdbuf", "time", "xargs",
];

impl InterpreterRule {
    /// Whether `prog` (a lowercased basename) invokes this wrapper: by exact
    /// program name, or by the dialect it resolves to.
    pub fn matches(&self, prog: &str, shell: Option<Shell>) -> bool {
        self.programs.contains(&prog) || shell.is_some_and(|s| self.shells.contains(&s))
    }
}

impl Shell {
    /// The dialect a shell program (or path) resolves to, as Go's
    /// `shellenv.ShellFromPath` resolves `$SHELL`: trimmed, backslashes as
    /// slashes, the last element, lowercased, `.exe` dropped. `ksh` and
    /// `ksh93` are bash (mksh refuses what AT&T ksh93 accepts).
    pub fn of_shell_path(path: &str) -> Option<Shell> {
        let slashed = path.trim().replace('\\', "/");
        let lowered = go_text::to_lower(base_name(&slashed));
        match lowered.strip_suffix(".exe").unwrap_or(&lowered) {
            "bash" | "ksh" | "ksh93" => Some(Shell::Bash),
            "zsh" => Some(Shell::Zsh),
            "sh" | "dash" | "ash" | "busybox" => Some(Shell::Sh),
            "mksh" | "loksh" | "oksh" | "pdksh" => Some(Shell::Mksh),
            "pwsh" | "powershell" => Some(Shell::Pwsh),
            "cmd" => Some(Shell::Cmd),
            _ => None,
        }
    }
}

/// An inner command string and the dialect it is written in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wrapped {
    pub inner: String,
    pub shell: Shell,
}

/// A program word reduced to its basename, BOTH `/` and `\` separators,
/// whatever the host: `C:\Windows\System32\cmd.exe` is `cmd.exe` on a POSIX
/// host too, or the tables never match and the inner command is never read.
pub fn argv_base(program: &str) -> &str {
    program
        .rfind(['/', '\\'])
        .map_or(program, |i| &program[i + 1..])
}

/// The inner command string and its dialect, if `argv` is an interpreter
/// wrapper invocation.
pub fn wrapped_command(argv: &[String], outer: Shell) -> Option<Wrapped> {
    let program = argv.first()?;
    let prog = go_text::to_lower(argv_base(program));
    let shell = Shell::of_shell_path(&prog);
    let args = &argv[1..];
    if let Some(inner) = env_split_string(&prog, args) {
        return Some(Wrapped {
            inner,
            shell: outer,
        });
    }
    for rule in &INTERPRETER_RULES {
        if !rule.matches(&prog, shell) {
            continue;
        }
        let Some(inner) = extract(rule, args) else {
            continue;
        };
        return Some(Wrapped {
            inner,
            shell: shell.unwrap_or(outer),
        });
    }
    None
}

/// The inner command's argv if `argv` is a prefix wrapper invocation: the
/// wrapper's own program and recognised options stripped. The argv is
/// cloned, so the nested command owns it.
pub fn prefix_wrapped(argv: &[String]) -> Option<Vec<String>> {
    let program = argv.first()?;
    let prog = go_text::to_lower(argv_base(program));
    let args = &argv[1..];
    let skip: fn(&[String]) -> Option<usize> = match prog.as_str() {
        "env" => skip_env,
        "command" => skip_command,
        "setsid" => skip_setsid,
        "nohup" => skip_nohup,
        "timeout" => skip_timeout,
        "nice" => skip_nice,
        "stdbuf" => skip_stdbuf,
        "time" => skip_time,
        "xargs" => skip_xargs,
        _ => return None,
    };
    let start = skip(args)?;
    let inner = &args[start..];
    (!inner.is_empty()).then(|| inner.to_vec())
}

/// An already-tokenized argv put back into one command string for another
/// frontend to tokenize again: a word holding whitespace, a quote, or
/// nothing is double-quoted so its boundary survives (`cmd /c bash -c "go
/// test"` must not re-split into `go` and `test`). A lone word is passed
/// through as it is: it is often a whole quoted payload the destination's
/// own tokenizer is meant to split.
pub fn join_words(words: &[String]) -> String {
    if let [only] = words {
        return only.clone();
    }
    words
        .iter()
        .map(|w| {
            if w.is_empty() || w.contains([' ', '\t', '"', '\'']) {
                format!("\"{}\"", w.replace('"', "\\\""))
            } else {
                w.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract(rule: &InterpreterRule, args: &[String]) -> Option<String> {
    if rule.flag.is_empty() {
        return (!args.is_empty()).then(|| join_words(args));
    }
    for (i, arg) in args.iter().enumerate() {
        if !flag_matches(rule, arg) {
            continue;
        }
        let mut rest = &args[i + 1..];
        if rule.join_rest {
            return (!rest.is_empty()).then(|| join_words(rest));
        }
        // POSIX `-c`: the command string is the first OPERAND after the
        // flag. A shell skips options after `-c`, honours `--`, and reads
        // an argument-consuming option's value (`-o name`, also one bundled
        // into the matched cluster like `-oc name`) from the next word.
        if cluster_takes_opt_arg(arg) {
            rest = rest.get(1..)?;
        }
        return posix_command_operand(rest);
    }
    None
}

/// The command string of `env -S STRING`, which makes env an interpreter
/// wrapper: the string is re-parsed in the surrounding dialect.
fn env_split_string(prog: &str, args: &[String]) -> Option<String> {
    if prog != "env" {
        return None;
    }
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-S" || a == "--split-string" {
            return args.get(i + 1).cloned();
        } else if let Some(rest) = a.strip_prefix("--split-string=") {
            return Some(rest.to_string());
        } else if let Some(rest) = a.strip_prefix("-S") {
            return Some(rest.to_string());
        } else if matches!(a, "-u" | "--unset" | "-C" | "--chdir") {
            i += 2; // these consume the next token as their argument
            continue;
        } else if is_env_assignment(a) || is_posix_option(a) {
            i += 1;
            continue;
        }
        return None; // the first operand: a prefix invocation
    }
    None
}

fn posix_command_operand(args: &[String]) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        let tok = args[i].as_str();
        if tok == "--" {
            return args.get(i + 1).cloned();
        }
        if is_posix_option(tok) {
            if cluster_takes_opt_arg(tok) {
                i += 1;
            }
            i += 1;
            continue;
        }
        return Some(tok.to_string());
    }
    None
}

/// An option token (`-x`, `--long`, `+o`), not an operand: a lone `-` and
/// the empty string are operands.
fn is_posix_option(tok: &str) -> bool {
    tok.len() > 1 && (tok.starts_with('-') || tok.starts_with('+'))
}

/// A short-option token that bundles `-o`/`+o`, whose option name is the
/// next word. Long options never.
fn cluster_takes_opt_arg(tok: &str) -> bool {
    is_posix_option(tok) && !tok.starts_with("--") && tok[1..].contains(['o', 'O'])
}

fn flag_matches(rule: &InterpreterRule, arg: &str) -> bool {
    if rule.case_fold {
        return go_text::to_lower(arg) == go_text::to_lower(rule.flag);
    }
    arg == rule.flag || (rule.cluster && cluster_has_flag(arg, rule.flag))
}

/// Whether `arg` is a bundled short-option cluster (one dash, more than
/// one letter, all letters) carrying `flag`'s letter: `-ec` and `-ce` for
/// `-c`.
fn cluster_has_flag(arg: &str, flag: &str) -> bool {
    let &[b'-', letter] = flag.as_bytes() else {
        return false;
    };
    let bytes = arg.as_bytes();
    if bytes.len() <= 2 || bytes[0] != b'-' || bytes[1] == b'-' {
        return false;
    }
    let mut found = false;
    for c in arg[1..].chars() {
        if !c.is_alphabetic() {
            return false;
        }
        found |= c == char::from(letter);
    }
    found
}

fn is_env_assignment(tok: &str) -> bool {
    let Some(eq) = tok.find('=') else {
        return false;
    };
    eq > 0
        && tok[..eq]
            .chars()
            .enumerate()
            .all(|(i, c)| c.is_alphabetic() || c == '_' || (i > 0 && c.is_numeric()))
}

fn has_prefix(a: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|p| a.starts_with(p))
}

/// The index where the inner command begins, once `args[..i]` are the
/// wrapper's own; none when nothing is left.
fn found(args: &[String], i: usize) -> Option<usize> {
    (i < args.len()).then_some(i)
}

fn skip_env(args: &[String]) -> Option<usize> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if is_env_assignment(a) {
            i += 1;
        } else if a == "-S" || a == "--split-string" || has_prefix(a, &["--split-string=", "-S"]) {
            return None; // the interpreter form: env_split_string's
        } else if matches!(a, "-i" | "--ignore-environment" | "-0" | "--null") {
            i += 1;
        } else if matches!(a, "-u" | "--unset" | "-C" | "--chdir") {
            i += 2;
        } else if has_prefix(a, &["--unset=", "--chdir="]) || is_posix_option(a) {
            i += 1;
        } else {
            break;
        }
    }
    found(args, i)
}

fn skip_options(args: &[String]) -> Option<usize> {
    let i = args.iter().take_while(|a| is_posix_option(a)).count();
    found(args, i)
}

fn skip_command(args: &[String]) -> Option<usize> {
    skip_options(args)
}

fn skip_setsid(args: &[String]) -> Option<usize> {
    skip_options(args)
}

fn skip_nohup(args: &[String]) -> Option<usize> {
    match args.first().map(String::as_str) {
        None | Some("--help" | "--version") => None,
        Some(_) => Some(0),
    }
}

/// Skips options by `rule`: each token `takes` consumes the next one too,
/// each `glued` form stands alone, a `bare` option stands alone, and any
/// other option-shaped token is skipped by itself.
fn skip_by(args: &[String], takes: &[&str], glued: &[&str], bare: impl Fn(&str) -> bool) -> usize {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if takes.contains(&a) {
            i += 2;
        } else if has_prefix(a, glued) || bare(a) || is_posix_option(a) {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn skip_timeout(args: &[String]) -> Option<usize> {
    let i = skip_by(
        args,
        &["-s", "--signal", "-k", "--kill-after"],
        &["--signal=", "--kill-after="],
        |a| matches!(a, "--preserve-status" | "--foreground" | "-v" | "--verbose"),
    );
    // The mandatory DURATION operand, then the command.
    found(args, i)?;
    found(args, i + 1)
}

fn skip_nice(args: &[String]) -> Option<usize> {
    let i = skip_by(args, &["-n", "--adjustment"], &["--adjustment="], |a| {
        a.len() >= 2 && a.starts_with('-') && a[1..].bytes().all(|b| b.is_ascii_digit())
    });
    found(args, i)
}

fn skip_stdbuf(args: &[String]) -> Option<usize> {
    let i = skip_by(
        args,
        &["-i", "-o", "-e", "--input", "--output", "--error"],
        &["--input=", "--output=", "--error="],
        |_| false,
    );
    found(args, i)
}

fn skip_time(args: &[String]) -> Option<usize> {
    let i = skip_by(
        args,
        &["-o", "--output", "-f", "--format"],
        &["--output=", "--format="],
        |a| {
            matches!(
                a,
                "-p" | "--portability" | "-a" | "--append" | "-v" | "--verbose" | "-q" | "--quiet"
            )
        },
    );
    found(args, i)
}

fn skip_xargs(args: &[String]) -> Option<usize> {
    let i = skip_by(
        args,
        &[
            "-n",
            "-P",
            "-I",
            "-d",
            "-s",
            "-E",
            "-a",
            "--max-args",
            "--max-procs",
            "--replace",
            "--delimiter",
            "--max-chars",
            "--eof",
            "--arg-file",
        ],
        &[
            "--max-args=",
            "--max-procs=",
            "--replace=",
            "--delimiter=",
            "--max-chars=",
            "--eof=",
            "--arg-file=",
        ],
        |a| {
            matches!(
                a,
                "-0" | "-r"
                    | "-t"
                    | "-p"
                    | "--null"
                    | "--no-run-if-empty"
                    | "--verbose"
                    | "--interactive"
            )
        },
    );
    found(args, i)
}

#[cfg(test)]
#[path = "wrap.test.rs"]
mod tests;
