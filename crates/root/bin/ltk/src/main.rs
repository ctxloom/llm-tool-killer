//! ltk: a pre-tool hook that inspects each shell command or file edit an
//! agent is about to run and redirects it when a rule matches. The
//! composition root: it hands guard-cli the command line (the hook's
//! `evaluate` joins it in its slice) and the config source the config
//! verbs read, runs the command it reads,
//! and reports what the frontend reports: the program's name and version
//! by reflection (its package's), and file-lock's lock protocol. It holds
//! no logic of its own.

use std::io::{self, IsTerminal, Read};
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
        guard_application::EN_US,
        claude_hook::EN_US,
        confirm_store::EN_US,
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

/// The hook's payload: all of stdin.
struct Stdin;

impl guard_cli::Input for Stdin {
    fn read_all(&self) -> Result<Vec<u8>, String> {
        let mut payload = Vec::new();
        io::stdin()
            .lock()
            .read_to_end(&mut payload)
            .map(|_| payload)
            .map_err(|e| e.to_string())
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

/// The process's surroundings the composition is run over: its
/// filesystem, environment, clock and stdin. `main` hands it the real ones;
/// the acceptance tests hand it their own, which is how a clock is moved and
/// a payload fed without a process.
struct Surroundings<'a> {
    context: Context,
    fs: file_system::Os,
    environment: &'a (dyn guard_ports::Environment + Sync),
    clock: &'a dyn guard_ports::Clock,
    input: &'a dyn guard_cli::Input,
}

/// An environment borrowed, for a frontend that owns its own.
struct Borrowed<'a>(&'a (dyn guard_ports::Environment + Sync));

impl guard_ports::Environment for Borrowed<'_> {
    fn var(&self, name: &str) -> Option<String> {
        self.0.var(name)
    }

    fn home_of(&self, user: &str) -> Option<String> {
        self.0.home_of(user)
    }
}

/// The command line `args` (the program's name first), composed and run
/// over `surroundings`, writing to `stdout` and `stderr`: the exit code.
fn run(
    args: impl IntoIterator<Item = std::ffi::OsString>,
    surroundings: &Surroundings<'_>,
    catalog: &presentation::Catalog,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> u8 {
    let context = &surroundings.context;
    let invocation = match guard_cli::parse(args, context, catalog, stdout, stderr) {
        Ok(invocation) => invocation,
        Err(code) => return code,
    };
    let fs = &surroundings.fs;
    let source = rules_config::FsConfigSource::new(fs);
    let submodules = gitmodules::FsSubmodules::new(fs);
    let posix = posix_frontend::PosixFrontend::new(Borrowed(surroundings.environment));
    // S4's wrappers, and the cmd and pwsh frontends, join here.
    let frontends: [&dyn guard_ports::Frontend; 1] = [&posix];
    let claude = claude_hook::ClaudeCode;
    let engines: [&dyn guard_ports::HookEngine; 1] = [&claude];
    let stores = confirm_store::FsConfirmStores(fs);
    let wiring = guard_cli::Wiring {
        config: &source,
        rules: &source,
        submodules: &submodules,
        frontends: &frontends,
        wrappers: &guard_ports::NoWrappers,
        environment: surroundings.environment,
        schemas: &ConfigSchemas,
        engines: &engines,
        stores: &stores,
        clock: surroundings.clock,
        input: surroundings.input,
    };
    guard_cli::run_with(invocation, context, catalog, &wiring, stdout, stderr)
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
    let fs = filesystem();
    let environment = system::ProcessEnvironment::new(fs.clone());
    let surroundings = Surroundings {
        context,
        fs,
        environment: &environment,
        clock: &system::SystemClock,
        input: &Stdin,
    };
    // Stdout and stderr are locked for one call at a time.
    let (stdout, stderr) = (io::stdout(), io::stderr());
    ExitCode::from(run(
        std::env::args_os(),
        &surroundings,
        &catalog,
        &mut stdout.lock(),
        &mut stderr.lock(),
    ))
}

#[cfg(test)]
#[path = "main.test.rs"]
mod tests;
