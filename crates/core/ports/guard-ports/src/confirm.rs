//! What the hook host speaks and what the hook keeps: the engine adapter
//! that decodes a payload and encodes a deny, and the confirm store.

use coded_diagnostic::Diagnostic;
use command_graph::Shell;
use confirm_policy::Band;

/// A tool call as an engine reports it, engine-neutral: either a command
/// (`command`, from a shell tool) or a file edit (`file_path`), never both
/// as far as a rule is concerned (a file path wins).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Request {
    pub tool_name: String,
    pub command: String,
    /// The dialect the tool names, when it does (a PowerShell tool is pwsh);
    /// none lets the config, the host's shell and bash decide.
    pub shell: Option<Shell>,
    pub file_path: String,
    /// The installed hook matched this call (it is running at all) but the
    /// adapter does not recognise the tool, so no rule could be read
    /// against it: the one deliberate exception to the hook's fail-open
    /// posture.
    pub ungated: bool,
}

/// A deny as one host reads it: what is written to each stream and the exit
/// code its protocol blocks with.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Denied {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit: u8,
}

/// One hook host's wire: how it writes a payload and how it reads a deny.
pub trait HookEngine: Sync {
    /// The engine's name, as `--engine` names it.
    fn name(&self) -> &str;

    /// The tool call a payload reports, or why it cannot be read.
    fn decode(&self, input: &[u8]) -> Result<Request, Box<dyn Diagnostic>>;

    /// A deny with `reason`, as the host reads it. Claude Code reads a
    /// decision on stdout with exit 0; opencode's plugin reads exit 2 with
    /// the reason on stderr.
    fn deny(&self, reason: &str) -> Denied;
}

/// What a confirm step does to the entry of its key.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Change {
    /// Leave it as it is: nothing is written.
    Keep,
    /// Hold this band under the key.
    Set(Band),
    /// Spend the key's band.
    Clear,
}

/// The overrides armed and not yet spent, kept between hook runs (several of
/// which may run at once: an agent issues parallel tool calls).
///
/// A step is one atomic read-merge-write of the ONE entry it concerns: the
/// store is read fresh under the lock, the step sees the key's band, and
/// what it answers is merged into what is there now, so no run can write
/// back an entry another spent, and none can lose another's arm.
pub trait ConfirmStore {
    /// Runs `step` exactly once with the band held under `key` at `now` (none
    /// when there is none, the store cannot be read or cannot be locked),
    /// applies what it answers, and says what went wrong keeping it. What
    /// goes wrong never changes the decision the step made: it only means
    /// the override may not take effect.
    fn transact(
        &self,
        key: &str,
        now: i64,
        step: &mut dyn FnMut(Option<Band>) -> Change,
    ) -> Vec<Box<dyn Diagnostic>>;
}

/// Where the overrides are kept: the store for a state file, which is
/// anchored to the config that decided (so a host that runs its hooks in
/// another directory still finds the same one).
pub trait ConfirmStores {
    /// The store at `state_path`.
    fn at(&self, state_path: &str) -> Box<dyn ConfirmStore + '_>;
}
