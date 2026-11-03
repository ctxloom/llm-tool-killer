//! ltk: a pre-tool hook that inspects each shell command or file edit an
//! agent is about to run and redirects it when a rule matches. The
//! composition root: it parses the command line (guard-cli's commands, the
//! hook's `evaluate` in its slice), hands the frontend the command parsed,
//! and reports what the frontend reports: the program's name and version
//! by reflection (its package's), and file-lock's lock protocol. It holds
//! no logic of its own.

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use guard_cli::{Context, Stdout};

/// The binary's en-US catalog: every diagnostic the command line can
/// raise.
fn catalog() -> Result<angzarr_presentation::Catalog, angzarr_presentation::CatalogError> {
    guard_cli::catalog(&[])
}

/// The command line.
#[derive(clap::Parser, Debug)]
#[command(name = env!("CARGO_PKG_NAME"), about = "Guide the commands an agent runs")]
struct Cli {
    #[command(flatten)]
    globals: guard_cli::Globals,
    #[command(subcommand)]
    command: guard_cli::Command,
}

/// What the command line reads from the process besides its arguments.
fn context() -> Context {
    Context {
        program: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        lock_protocol: file_lock::LOCK_PROTOCOL,
        stdout: match io::stdout().is_terminal() {
            true => Stdout::Terminal,
            false => Stdout::Redirected,
        },
    }
}

fn main() -> ExitCode {
    let context = context();
    let catalog = match catalog() {
        Ok(catalog) => catalog,
        Err(e) => {
            eprintln!("{}: {e}", context.program);
            return ExitCode::FAILURE;
        }
    };
    // Stdout and stderr are locked for one call at a time.
    let (stdout, stderr) = (io::stdout(), io::stderr());
    let parsed = guard_cli::parse(
        std::env::args_os(),
        &context,
        &catalog,
        &mut stdout.lock(),
        &mut stderr.lock(),
    );
    let Cli { globals, command } = match parsed {
        Ok(cli) => cli,
        Err(code) => return ExitCode::from(code),
    };
    ExitCode::from(guard_cli::run(
        command,
        globals,
        &context,
        &catalog,
        &mut stdout.lock(),
        &mut stderr.lock(),
    ))
}

#[cfg(test)]
#[path = "main.test.rs"]
mod tests;
