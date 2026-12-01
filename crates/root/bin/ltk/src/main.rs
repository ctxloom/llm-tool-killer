//! ltk: a pre-tool hook that inspects each shell command or file edit an
//! agent is about to run and redirects it when a rule matches. The
//! composition root: it hands guard-cli the command line (the hook's
//! `evaluate` joins it in its slice) and the config source the config
//! verbs read, runs the command it reads,
//! and reports what the frontend reports: the program's name and version
//! by reflection (its package's), and file-lock's lock protocol. It holds
//! no logic of its own.

use std::io::{self, IsTerminal};
use std::process::ExitCode;

use guard_cli::{Context, Stdout};

/// The binary's en-US catalog: every diagnostic the command line can
/// raise.
fn catalog() -> Result<presentation::Catalog, presentation::CatalogError> {
    guard_cli::catalog(&[
        command_rules::EN_US,
        rules_config::EN_US,
        gitmodules::EN_US,
        posix_frontend::EN_US,
        cmd_frontend::EN_US,
        pwsh_frontend::EN_US,
        hook_opencode::EN_US,
        denial_log::EN_US,
    ])
}

/// The filesystem the config is found on: the real one, from the working
/// directory (none, when the process has none to read).
fn filesystem() -> file_system::Os {
    match std::env::current_dir() {
        Ok(cwd) => file_system::Os::new(os::host(), &cwd)
            .unwrap_or_else(|e| file_system::Os::without_cwd(os::host(), e)),
        Err(e) => file_system::Os::without_cwd(os::host(), e),
    }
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
    let fs = filesystem();
    let source = rules_config::FsConfigSource::new(&fs);
    let submodules = gitmodules::FsSubmodules::new(&fs);
    let environment = system::ProcessEnvironment::new(fs.clone());
    // The frontends, one per family of dialects, and the wrapper expander
    // over them: bash -c, eval, env, timeout, cmd /c, pwsh -Command, ...
    let mut frontends = guard_application::Frontends::new();
    frontends.register(Box::new(posix_frontend::PosixFrontend::new(
        system::ProcessEnvironment::new(fs.clone()),
    )));
    frontends.register(Box::new(cmd_frontend::CmdFrontend::new()));
    frontends.register(Box::new(pwsh_frontend::PwshFrontend::new(
        pwsh_frontend::ProcessRunner::new(Box::new(fs.clone()), std::env::vars_os().collect()),
    )));
    let registry: [&dyn guard_ports::Frontend; 1] = [&frontends];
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
    let opencode = hook_opencode::OpenCode;
    let hooks: [&dyn guard_ports::HookAdapter; 1] = [&opencode];
    let input = system::ProcessInput;
    let denials = denial_log::FsDenialLog::new(&fs);
    let clock = system::SystemClock;
    let wiring = guard_cli::Wiring {
        manage: &services,
        config: &source,
        rules: &source,
        submodules: &submodules,
        frontends: &registry,
        wrappers: &frontends,
        environment: &environment,
        schemas: &ConfigSchemas,
        hooks: &hooks,
        input: &input,
        denials: &denials,
        clock: &clock,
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
