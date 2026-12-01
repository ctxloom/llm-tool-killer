//! Where a hook's payload comes from.

use std::io;

/// Where the payload comes from: the hook's standard input.
pub trait HookInput {
    /// Everything the host wrote.
    ///
    /// # Errors
    /// The input could not be read.
    fn read(&self) -> io::Result<Vec<u8>>;
}

/// No input at all.
pub struct NoInput;

impl HookInput for NoInput {
    fn read(&self) -> io::Result<Vec<u8>> {
        Ok(Vec::new())
    }
}
