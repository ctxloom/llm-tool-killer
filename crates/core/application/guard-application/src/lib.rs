//! The guard's use cases: Decide, Check, Gate, Install and Uninstall. S4
//! brings the frontends' registry and the wrapper re-parse loop over it.

mod error;
mod frontends;

#[cfg(any(test, feature = "test-support"))]
pub use error::diagnostic_samples;
pub use error::{UnsupportedShell, EN_US};
pub use frontends::{Expansion, Frontends, MAX_WRAP_DEPTH};
