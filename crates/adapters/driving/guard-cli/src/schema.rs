//! `config schema`: the JSON Schema of a generation of the config, which
//! the config reader holds (the composition root hands it over as
//! [`Schemas`], so this crate knows nothing of the reader).

use std::io::Write;
use std::ops::RangeInclusive;

use crate::error::CliError;

/// The schemas of the config's generations.
pub trait Schemas {
    /// The generations that have a schema.
    fn generations(&self) -> RangeInclusive<u32>;

    /// The schema of `generation`, as printed, or none when it has none.
    fn render(&self, generation: u32) -> Option<String>;
}

/// Print the schema of the generation `asked` (the current one when not
/// given) on `out`.
pub(crate) fn print(
    _schemas: &dyn Schemas,
    _asked: Option<&str>,
    _out: &mut dyn Write,
) -> Result<(), CliError> {
    Ok(())
}

#[cfg(test)]
#[path = "schema.test.rs"]
mod tests;
