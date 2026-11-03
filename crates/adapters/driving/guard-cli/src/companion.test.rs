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
        ("yml", Format::Yaml),
        ("txt", Format::Text),
        ("YAML", Format::Yaml),
        (" Text ", Format::Text),
        ("TXT", Format::Text),
    ] {
        assert_eq!(value.parse::<Format>(), Ok(format), "{value:?}");
    }
    for value in ["", " ", "bogus", "jsonl"] {
        assert_eq!(
            value.parse::<Format>(),
            Err(CliError::UnsupportedFormat {
                value: value.to_string()
            }),
            "{value:?}"
        );
    }
}

// An explicit empty --format is text, as clifmt's ResolveFormat reads it.
#[test]
fn test_an_explicit_empty_format_is_text() {
    assert_eq!(
        Format::chosen(Some(""), Stdout::Redirected),
        Ok(Format::Text)
    );
    assert_eq!(
        Format::chosen(Some(" "), Stdout::Redirected),
        Err(CliError::UnsupportedFormat {
            value: " ".to_string()
        })
    );
}

// clifmt's error envelope, in the structured formats only.
#[test]
fn test_the_error_envelope_is_clifmts_in_the_structured_formats() {
    let message = "unknown flag: --a'b";
    assert_eq!(
        Format::Json.envelope(message).as_deref(),
        Some("{\n  \"error\": \"unknown flag: --a'b\"\n}\n")
    );
    assert_eq!(
        Format::Yaml.envelope(message).as_deref(),
        Some("error: 'unknown flag: --a''b'\n")
    );
    assert_eq!(
        Format::Toml.envelope(message).as_deref(),
        Some("error = \"unknown flag: --a'b\"\n")
    );
    assert_eq!(Format::Text.envelope(message), None);
    assert_eq!(Format::Markdown.envelope(message), None);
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
