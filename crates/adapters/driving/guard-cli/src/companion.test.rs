//! The formats `version` answers in, as Go's clifmt reads their names.

use super::Format;
use crate::{CliError, Stdout};

#[test]
fn test_a_format_is_read_as_clifmt_reads_it() {
    for (value, format) in [
        ("json", Format::Json),
        ("yaml", Format::Yaml),
        ("toml", Format::Toml),
        ("text", Format::Text),
        ("markdown", Format::Markdown),
        ("md", Format::Markdown),
        ("YAML", Format::Yaml),
        (" Text ", Format::Text),
    ] {
        assert_eq!(value.parse::<Format>(), Ok(format), "{value:?}");
    }
    assert_eq!(
        "yml".parse::<Format>(),
        Err(CliError::UnsupportedFormat {
            value: "yml".to_string()
        })
    );
}

#[test]
fn test_no_format_is_text_on_a_terminal_and_json_off_one() {
    assert_eq!(Format::chosen(None, Stdout::Terminal), Ok(Format::Text));
    assert_eq!(Format::chosen(None, Stdout::Redirected), Ok(Format::Json));
    assert_eq!(
        Format::chosen(Some("toml"), Stdout::Terminal),
        Ok(Format::Toml)
    );
}
