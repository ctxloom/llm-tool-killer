//! The guard's use cases. `manage install` and `manage uninstall` are here
//! (S7); Decide, Check and Gate come with their slices.

mod diagnostics;
mod manage;
mod status;

#[cfg(any(test, feature = "test-support"))]
pub use diagnostics::diagnostic_samples;
pub use diagnostics::{ManageError, Notice, EN_US};
pub use manage::{install, uninstall, Action, Existing, Request, Scope, Services, Starter, Write};
pub use status::{status, EngineStatus, FileScope, Status, FORMAT};
