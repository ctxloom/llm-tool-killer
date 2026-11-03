//! The companion contract ctxloom reads from ltk: `version --format json`,
//! which its boot probe parses (`name`, `version`, and `lock_protocol`,
//! which it asks of every running binary before it removes a lock file),
//! and `loadout --format yaml`, the document of the hooks and context ltk
//! contributes to a session.

use std::str::FromStr;

use angzarr_presentation::{Format, UnknownFormat};

/// A `--format` value: one of presentation's formats, or `yaml`, which
/// only `loadout` speaks.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Asked {
    Format(Format),
    Yaml,
}

impl FromStr for Asked {
    type Err = UnknownFormat;

    fn from_str(_value: &str) -> Result<Asked, UnknownFormat> {
        todo!("S0: a --format value")
    }
}
