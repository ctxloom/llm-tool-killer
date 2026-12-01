//! `config schema`: the JSON Schema of a generation of the config, which
//! the config reader holds (the composition root hands it over as
//! [`Schemas`], so this crate knows nothing of the reader).

use std::io::Write;
use std::ops::RangeInclusive;

use crate::error::CliError;
use crate::output_failed;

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
    schemas: &dyn Schemas,
    asked: Option<&str>,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let generations = schemas.generations();
    let generation = match asked {
        // The newest is the current one.
        None => *generations.end(),
        Some(text) => text
            .parse::<u32>()
            .map_err(|_| CliError::SchemaVersionInvalid {
                text: text.to_string(),
            })?,
    };
    let schema = schemas.render(generation).ok_or(CliError::NoSuchSchema {
        generation,
        first: *generations.start(),
        last: *generations.end(),
    })?;
    out.write_all(schema.as_bytes()).map_err(output_failed)
}

#[cfg(test)]
#[path = "schema.test.rs"]
mod tests;
