//! A JSON Schema for each generation of the config (`ltk config schema`).

use std::ops::RangeInclusive;

use serde_json::Value;

use crate::{CURRENT, OLDEST};

/// The generations with a schema: those the reader reads.
pub const GENERATIONS: RangeInclusive<u32> = OLDEST..=CURRENT;

/// The schema of generation `generation`, or none when it is not one the
/// reader reads.
pub fn schema(_generation: u32) -> Option<Value> {
    None
}

#[cfg(test)]
#[path = "schema.test.rs"]
mod tests;
