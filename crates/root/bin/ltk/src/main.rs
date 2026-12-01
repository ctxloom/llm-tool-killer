//! ltk: a pre-tool hook that inspects each shell command or file edit an
//! agent is about to run and redirects it when a rule matches. The
//! composition root: it hands guard-cli the command line (the hook's
//! `evaluate` joins it in its slice), runs the command it reads,
//! and reports what the frontend reports: the program's name and version
//! by reflection (its package's), and file-lock's lock protocol. It holds
//! no logic of its own.

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use guard_cli::{Context, Stdout};

/// The binary's en-US catalog: every diagnostic the command line can
/// raise.
fn catalog() -> Result<presentation::Catalog, presentation::CatalogError> {
    guard_cli::catalog(&[])
}

/// What the command line reads from the process besides its arguments.
fn context() -> Context {
    Context {
        program: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        lock_protocol: file_lock::LOCK_PROTOCOL,
        stdout: if io::stdout().is_terminal() {
            Stdout::Terminal
        } else {
            Stdout::Redirected
        },
    }
}

/// The config's schemas, as the config reader holds them.
struct ConfigSchemas;

impl guard_cli::Schemas for ConfigSchemas {
    fn generations(&self) -> std::ops::RangeInclusive<u32> {
        rules_config::GENERATIONS
    }

    fn render(&self, generation: u32) -> Option<String> {
        rules_config::schema(generation).map(|schema| format!("{schema:#}\n"))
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
    let invocation = match parsed {
        Ok(invocation) => invocation,
        Err(code) => return ExitCode::from(code),
    };
    // The filesystem `manage` works through: the working directory's, over
    // the host. Its relative paths are the working directory's.
    let fs = match std::env::current_dir().and_then(|cwd| file_system::Os::new(os::host(), &cwd)) {
        Ok(fs) => fs,
        Err(e) => {
            eprintln!("{}: working directory: {e}", context.program);
            return ExitCode::FAILURE;
        }
    };
    // Go's os.UserHomeDir: the host's home variable, set and not empty.
    let home = std::env::var_os(os::host().flavor().home_var())
        .filter(|home| !home.is_empty())
        .map(std::path::PathBuf::from);
    let services = guard_application::Services {
        fs: &fs,
        engines: &[&claude_settings::ClaudeCode],
        rules: &guard_lib::RulesInText,
        starters: guard_lib::STARTERS,
        home: home.as_deref(),
    };
    let wiring = guard_cli::Wiring {
        schemas: &ConfigSchemas,
        manage: &services,
    };
    ExitCode::from(guard_cli::run(
        invocation,
        &context,
        &wiring,
        &catalog,
        &mut stdout.lock(),
        &mut stderr.lock(),
    ))
}

#[cfg(test)]
#[path = "main.test.rs"]
mod tests;
