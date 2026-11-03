//! Text as Go writes it, where Go ltk's answers carry it: `%q` and `%#q`
//! quoting (strconv), which every error naming a value uses (the command
//! line's, the rule language's), and one string in each structured format
//! clifmt renders its error envelope in (encoding/json, yaml.v3, go-toml
//! v2); and `strings.ToLower`, as a Windows program name is lowered.
//! Parity with Go ltk 0.7 is the owner's ruling (2026-11-02).
//!
//! Go reads a word as bytes and Rust as UTF-8, so a command line that is
//! not UTF-8 never reaches these (the binary reads it lossily).

/// `s` quoted as Go's `%q` (strconv.Quote): double quotes; `"` and `\`
/// escaped; `\a \b \f \n \r \t \v`; other C0 controls and DEL as `\xNN`;
/// any other character that is not printable as `\uNNNN` or
/// `\UNNNNNNNN`; everything else as it is.
pub fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        escaped(c, '"', &mut out);
    }
    out.push('"');
    out
}

/// A byte quoted as Go's `%q` quotes an integer: the character with that
/// code point, in single quotes, escaped as strconv.QuoteRune does. pflag
/// names an unknown shorthand this way, a byte at a time, so the first
/// byte of `é` is `'Ã'`.
pub fn quote_byte(b: u8) -> String {
    let mut out = String::from('\'');
    escaped(char::from(b), '\'', &mut out);
    out.push('\'');
    out
}

/// Words as Go's `%#q` writes a `[]string`: in brackets, space-separated,
/// each backquoted when strconv.CanBackquote allows and `%q`-quoted
/// otherwise.
pub fn quote_words(words: &[String]) -> String {
    let quoted: Vec<String> = words
        .iter()
        .map(|word| match can_backquote(word) {
            true => format!("`{word}`"),
            false => quote(word),
        })
        .collect();
    format!("[{}]", quoted.join(" "))
}

/// strconv.CanBackquote: no control character but a tab, no DEL, no
/// backquote and no byte-order mark.
fn can_backquote(s: &str) -> bool {
    s.chars()
        .all(|c| !matches!(c, '`' | '\u{7f}' | '\u{feff}') && (c >= ' ' || c == '\t'))
}

/// `c` written into a Go quoted literal closed by `quote`
/// (strconv.appendEscapedRune).
fn escaped(c: char, quote: char, out: &mut String) {
    if c == quote || c == '\\' {
        out.push('\\');
        out.push(c);
        return;
    }
    if printable(c) {
        out.push(c);
        return;
    }
    let short = match c {
        '\u{7}' => Some('a'),
        '\u{8}' => Some('b'),
        '\u{c}' => Some('f'),
        '\n' => Some('n'),
        '\r' => Some('r'),
        '\t' => Some('t'),
        '\u{b}' => Some('v'),
        _ => None,
    };
    let code = u32::from(c);
    match short {
        Some(letter) => {
            out.push('\\');
            out.push(letter);
        }
        None if c.is_ascii_control() => out.push_str(&format!("\\x{code:02x}")),
        None => match u16::try_from(code) {
            Ok(unit) => out.push_str(&format!("\\u{unit:04x}")),
            Err(_) => out.push_str(&format!("\\U{code:08x}")),
        },
    }
}

/// Whether Go's strconv.IsPrint takes `c` as printable: a letter, mark,
/// number, punctuation or symbol, or the ASCII space. Rust has no general
/// category tables (and the plan names no crate for them), so this takes
/// as printable everything that is no control, no space but the ASCII
/// one, no format character, no private-use character and no
/// noncharacter: a code point Unicode leaves unassigned, which Go does
/// not print, is printed here.
fn printable(c: char) -> bool {
    if c.is_ascii() {
        return c == ' ' || c.is_ascii_graphic();
    }
    let code = u32::from(c);
    let format = matches!(
        code,
        0xad | 0x600..=0x605
            | 0x61c
            | 0x6dd
            | 0x70f
            | 0x890..=0x891
            | 0x8e2
            | 0x180e
            | 0x200b..=0x200f
            | 0x202a..=0x202e
            | 0x2060..=0x2064
            | 0x2066..=0x206f
            | 0xfeff
            | 0xfff9..=0xfffb
            | 0x110bd
            | 0x110cd
            | 0x13430..=0x1343f
            | 0x1bca0..=0x1bca3
            | 0x1d173..=0x1d17a
            | 0xe0001
            | 0xe0020..=0xe007f
    );
    let private_use = matches!(code, 0xe000..=0xf8ff | 0xf0000..=0xffffd | 0x100000..=0x10fffd);
    let noncharacter = matches!(code, 0xfdd0..=0xfdef) || code & 0xfffe == 0xfffe;
    !(c.is_control() || c.is_whitespace() || format || private_use || noncharacter)
}

/// `s` as a JSON string, as encoding/json writes it: `<`, `>`, `&`,
/// U+2028 and U+2029 escaped too.
pub fn json_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' | '>' | '&' | '\u{2028}' | '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", u32::from(c)));
            }
            c if c < ' ' => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `message` as yaml.v3 writes a mapping's string value at the top level
/// with clifmt's indent of 2: plain when it can be, else single-quoted,
/// a literal block when it holds a line feed, double-quoted when neither
/// reads back the same. Only for an error's message: text that would
/// read back as another YAML type (`true`, `1.5`, `null`) is not told
/// apart. The value's last line break is the envelope's to write.
pub fn yaml_message(message: &str) -> String {
    let allowed = Scalar::analyze(message);
    let style = match (message.contains('\n'), allowed) {
        (true, Scalar { block: true, .. }) => Style::Literal,
        (true, _) => Style::Double,
        (false, Scalar { plain: true, .. }) => Style::Plain,
        (false, Scalar { single: true, .. }) => Style::Single,
        (false, _) => Style::Double,
    };
    let mut out = match style {
        Style::Plain => message.to_string(),
        Style::Single => single(message),
        Style::Double => double(message),
        Style::Literal => literal(message),
    };
    if out.ends_with('\n') {
        out.pop();
    }
    out
}

/// The scalar styles yaml.v3 writes a string in.
enum Style {
    Plain,
    Single,
    Double,
    Literal,
}

/// The styles a scalar may be written in, at the top level of a block
/// mapping (yaml_emitter_analyze_scalar).
#[derive(Copy, Clone)]
struct Scalar {
    plain: bool,
    single: bool,
    block: bool,
}

/// yaml.v3's line breaks.
fn is_break(c: char) -> bool {
    matches!(c, '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// yaml.v3's printable characters (is_printable).
fn yaml_printable(c: char) -> bool {
    matches!(u32::from(c), 0x0a | 0x20..=0x7e | 0xa0..=0xd7ff | 0xe000..=0xfffd) && c != '\u{feff}'
}

impl Scalar {
    fn analyze(value: &str) -> Scalar {
        let chars: Vec<char> = value.chars().collect();
        let blank = |i: usize| matches!(chars.get(i), Some(' ' | '\t'));
        let mut indicators = value.starts_with("---") || value.starts_with("...");
        let (mut line_breaks, mut special, mut tabs) = (false, false, false);
        let (mut break_space, mut space_break) = (false, false);
        let (mut previous_space, mut previous_break) = (false, false);
        let mut preceded_by_whitespace = true;
        for (i, &c) in chars.iter().enumerate() {
            let followed_by_whitespace = i + 1 >= chars.len() || blank(i + 1);
            let indicator = match (i, c) {
                (0, '#' | ',' | '[' | ']' | '{' | '}' | '&' | '*' | '!' | '|' | '>' | '\'')
                | (0, '"' | '%' | '@' | '`') => true,
                (0, '?' | ':' | '-') => followed_by_whitespace,
                (_, ':') => followed_by_whitespace,
                (_, '#') => preceded_by_whitespace,
                _ => false,
            };
            indicators |= indicator;
            match c {
                '\t' => tabs = true,
                c if !yaml_printable(c) => special = true,
                _ => {}
            }
            if c == ' ' {
                break_space |= previous_break;
                (previous_space, previous_break) = (true, false);
            } else if is_break(c) {
                line_breaks = true;
                space_break |= previous_space;
                (previous_space, previous_break) = (false, true);
            } else {
                (previous_space, previous_break) = (false, false);
            }
            preceded_by_whitespace = matches!(c, ' ' | '\t' | '\0') || is_break(c);
        }
        let leading = chars.first().is_some_and(|&c| c == ' ' || is_break(c));
        let trailing_space = chars.last() == Some(&' ');
        let trailing = trailing_space || chars.last().is_some_and(|&c| is_break(c));
        Scalar {
            // A break before or after a space is a line break too.
            plain: !(leading || trailing || tabs || special || line_breaks || indicators),
            single: !(break_space || space_break || tabs || special),
            block: !(trailing_space || space_break || special),
        }
    }
}

/// The indent of a top-level mapping's value: clifmt's 2. yaml.v3 writes
/// it before the first character of each line after a break; a line
/// never starts with a space where that happens (a space after a break
/// rules out single quotes, and a literal block's line is indented before
/// its first character, space or not).
const INDENT: &str = "  ";

/// A block scalar's indentation indicator, when its first line starts
/// with a space or a break: the indent.
const INDENT_HINT: char = '2';

/// yaml.v3's single-quoted scalar: `'` doubled; a break other than a line
/// feed (single quotes never hold one: a line feed asks for a literal
/// block) written as itself, the next line indented.
fn single(value: &str) -> String {
    let mut out = String::from('\'');
    let mut broke = false;
    for c in value.chars() {
        if is_break(c) {
            out.push(c);
            broke = true;
            continue;
        }
        if broke {
            out.push_str(INDENT);
            broke = false;
        }
        if c == '\'' {
            out.push('\'');
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// yaml.v3's double-quoted scalar: every character it cannot print, every
/// break, `"` and `\` escaped.
fn double(value: &str) -> String {
    let mut out = String::from('"');
    for c in value.chars() {
        if yaml_printable(c) && !is_break(c) && c != '"' && c != '\\' {
            out.push(c);
            continue;
        }
        let code = u32::from(c);
        match c {
            '\0' => out.push_str("\\0"),
            '\u{7}' => out.push_str("\\a"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{b}' => out.push_str("\\v"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\u{1b}' => out.push_str("\\e"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            // yaml.v3 also escapes U+00A0 as `\_`, but prints it: it is
            // never escaped.
            '\u{85}' => out.push_str("\\N"),
            '\u{2028}' => out.push_str("\\L"),
            '\u{2029}' => out.push_str("\\P"),
            _ if code <= 0xff => out.push_str(&format!("\\x{code:02X}")),
            _ if code <= 0xffff => out.push_str(&format!("\\u{code:04X}")),
            _ => out.push_str(&format!("\\U{code:08X}")),
        }
    }
    out.push('"');
    out
}

/// yaml.v3's literal block scalar: `|`, the indentation indicator when the
/// first line starts with a space or a break, the chomping indicator (`-`
/// for no final break, none for one, `+` for more), then each line
/// indented, an empty line left empty.
fn literal(value: &str) -> String {
    let mut out = String::from('|');
    if value.starts_with(' ') || value.starts_with(is_break) {
        out.push(INDENT_HINT);
    }
    let mut last = value.chars().rev();
    match (last.next(), last.next()) {
        (Some(c), _) if !is_break(c) => out.push('-'),
        (Some(_), Some(c)) if !is_break(c) => {}
        _ => out.push('+'),
    }
    out.push('\n');
    let mut broke = true;
    for c in value.chars() {
        if is_break(c) {
            out.push(c);
            broke = true;
            continue;
        }
        if broke {
            out.push_str(INDENT);
            broke = false;
        }
        out.push(c);
    }
    out
}

/// `s` as a TOML string, as go-toml v2 writes it: literal (`'...'`) when
/// it can be, else basic (`"..."`) with escapes.
pub fn toml_string(s: &str) -> String {
    if !s.chars().any(|c| c == '\'' || c == '\u{7f}' || c < ' ') {
        return format!("'{s}'");
    }
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || c == '\u{7f}' => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `s` lowercased as Go's `strings.ToLower` lowers it: each character by
/// its simple case mapping, one character for one, so the dotted capital
/// I (U+0130) is a plain `i` and a capital sigma is `σ` wherever it
/// stands, where Rust's `str::to_lowercase` writes `i̇` and a final `ς`.
pub fn to_lower(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            // The one character whose full lowercase mapping is not its
            // simple one (SpecialCasing's unconditional İ to i̇).
            '\u{130}' => 'i',
            // Every other character lowers to one character.
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

#[cfg(test)]
#[path = "lib.test.rs"]
mod tests;
