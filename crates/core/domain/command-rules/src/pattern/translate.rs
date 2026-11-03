//! RE2's surface syntax read as Go's regexp/syntax reads it (Perl mode,
//! as `regexp.Compile` parses), and written in regex's: every construct
//! RE2 reads is written so regex reads it the same, and every one RE2
//! refuses that regex would take is refused here. What both refuse is
//! left for regex to refuse.

/// The pattern written for regex, or why RE2 does not read it.
pub(super) fn translate(source: &str) -> Result<String, String> {
    let mut reader = Reader {
        chars: source.chars().collect(),
        at: 0,
        out: String::new(),
        last: Last::Nothing,
        groups: vec![Group::default()],
    };
    reader.pattern()?;
    Ok(reader.out)
}

/// The largest repetition count RE2 takes, and the largest product of
/// nested counts (regexp/syntax's repeatIsValid).
const MAX_REPEAT: u32 = 1000;

/// What the last thing read was, for a repetition operator after it.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Last {
    /// Nothing to repeat: the start, `(`, `|`, a flags group.
    Nothing,
    /// Something to repeat, and the product of the counts inside it.
    Atom(u32),
    /// A repetition, which RE2 refuses to repeat again but for one `?`.
    Repeat,
    /// A repetition made lazy by its `?`.
    Lazy,
}

/// An open group: the largest product of repetition counts inside it so
/// far.
#[derive(Copy, Clone, Default, Debug)]
struct Group {
    product: u32,
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    out: String,
    last: Last,
    groups: Vec<Group>,
}

/// The POSIX classes RE2 names, `[:name:]` inside a class.
const POSIX: [&str; 14] = [
    "alnum", "alpha", "ascii", "blank", "cntrl", "digit", "graph", "lower", "print", "punct",
    "space", "upper", "word", "xdigit",
];

/// `[0-9]`, `[0-9A-Za-z_]` and `[\t\n\f\r ]`: RE2's Perl classes, ASCII.
const DIGIT: &str = r"0-9";
const WORD: &str = r"0-9A-Za-z_";
const SPACE: &str = r"\t\n\x0C\r ";

impl Reader {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.at + offset).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        self.at += 1;
        c
    }

    /// The rest of the pattern from `at`, as text.
    fn rest(&self) -> String {
        self.chars[self.at.min(self.chars.len())..].iter().collect()
    }

    /// Something to repeat was written, holding repetitions whose counts
    /// multiply to `product`.
    fn atom(&mut self, product: u32) {
        self.last = Last::Atom(product);
        if let Some(group) = self.groups.last_mut() {
            group.product = group.product.max(product);
        }
    }

    fn pattern(&mut self) -> Result<(), String> {
        while let Some(c) = self.next() {
            match c {
                '\\' => self.escape()?,
                '[' => self.class()?,
                '(' => self.open()?,
                ')' => {
                    // The outermost frame is the pattern's own: a `)`
                    // closing it closes nothing.
                    if self.groups.len() < 2 {
                        return Err("unexpected ): `)`".to_string());
                    }
                    let inner = self.groups.pop().map_or(0, |g| g.product);
                    self.out.push(')');
                    self.atom(inner);
                }
                '|' => {
                    self.out.push('|');
                    self.last = Last::Nothing;
                }
                '*' | '+' | '?' => self.repeat(c, None)?,
                '{' => match self.counts() {
                    Some(counts) => self.repeat('{', Some(counts))?,
                    None => {
                        self.out.push_str(r"\{");
                        self.atom(0);
                    }
                },
                '}' => {
                    self.out.push_str(r"\}");
                    self.atom(0);
                }
                c => {
                    self.out.push(c);
                    self.atom(0);
                }
            }
        }
        Ok(())
    }

    /// A repetition operator: `*`, `+`, `?`, or `{min,max}` (already read).
    fn repeat(&mut self, op: char, counts: Option<(u32, Option<u32>)>) -> Result<(), String> {
        match (self.last, op) {
            (Last::Nothing, _) => Err(format!("missing argument to repetition operator: `{op}`")),
            (Last::Repeat, '?') => {
                self.out.push('?');
                self.last = Last::Lazy;
                Ok(())
            }
            (Last::Repeat | Last::Lazy, _) => {
                Err(format!("invalid nested repetition operator: `{op}`"))
            }
            (Last::Atom(inner), _) => {
                match counts {
                    Some((min, max)) => {
                        let count = max.unwrap_or(min);
                        let product = match count {
                            0 => inner,
                            count => count.saturating_mul(inner.max(1)),
                        };
                        if product > MAX_REPEAT {
                            return Err("invalid repeat count".to_string());
                        }
                        match max {
                            Some(max) => self.out.push_str(&format!("{{{min},{max}}}")),
                            None => self.out.push_str(&format!("{{{min},}}")),
                        }
                        if let Some(group) = self.groups.last_mut() {
                            group.product = group.product.max(product);
                        }
                    }
                    None => self.out.push(op),
                }
                self.last = Last::Repeat;
                Ok(())
            }
        }
    }

    /// `{n}`, `{n,}` or `{n,m}` after a `{` (already read), consumed, if
    /// RE2 reads one there: decimal counts with no leading zero, `n` at
    /// most `m`, both at most 1000. None leaves the `{` a literal; a
    /// count out of range is refused at the repetition.
    fn counts(&mut self) -> Option<(u32, Option<u32>)> {
        let start = self.at;
        let number = |reader: &mut Reader| -> Option<u32> {
            let from = reader.at;
            while reader.peek().is_some_and(|c| c.is_ascii_digit()) {
                reader.at += 1;
            }
            let digits: String = reader.chars[from..reader.at].iter().collect();
            if digits.is_empty() || (digits.len() > 1 && digits.starts_with('0')) {
                return None;
            }
            // Past u32 is past 1000: refused at the repetition.
            Some(digits.parse().unwrap_or(u32::MAX))
        };
        let parsed = (|| {
            let min = number(self)?;
            let max = match self.peek() {
                Some(',') => {
                    self.at += 1;
                    match self.peek() {
                        Some('}') => None,
                        _ => Some(number(self)?),
                    }
                }
                _ => Some(min),
            };
            (self.next() == Some('}')).then_some((min, max))
        })();
        match parsed {
            Some((min, max)) => Some((min, max)),
            None => {
                self.at = start;
                None
            }
        }
    }

    /// `(`, already read: a group, a flags group, or what RE2 refuses.
    fn open(&mut self) -> Result<(), String> {
        if self.peek() != Some('?') {
            self.out.push('(');
            self.groups.push(Group::default());
            self.last = Last::Nothing;
            return Ok(());
        }
        let rest = self.rest();
        // A look-behind (`(?<=`, `(?<!`) is written on as it is, and regex
        // refuses it.
        let named = ["?P<", "?<"]
            .into_iter()
            .find(|start| rest.starts_with(start));
        if let Some(start) = named {
            self.at += start.chars().count();
            self.out.push('(');
            self.out.push_str(start);
            self.groups.push(Group::default());
            self.last = Last::Nothing;
            return Ok(());
        }
        // Flags: RE2 takes i, m, s and U, `-` to clear them.
        let flags: String = rest[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let end = rest[1..].chars().nth(flags.chars().count());
        let unsupported = || format!("invalid or unsupported Perl syntax: `(?{flags}`");
        match end {
            Some(close @ (')' | ':')) => {
                if flags
                    .chars()
                    .any(|c| !matches!(c, 'i' | 'm' | 's' | 'U' | '-'))
                {
                    return Err(unsupported());
                }
                self.at += 1 + flags.chars().count() + 1;
                // RE2 takes `(?)` as no flags at all; regex refuses it.
                match (flags.is_empty(), close) {
                    (true, ')') => {}
                    _ => self.out.push_str(&format!("(?{flags}{close}")),
                }
                if close == ':' {
                    self.groups.push(Group::default());
                }
                self.last = Last::Nothing;
                Ok(())
            }
            // Lookaround and the rest: regex refuses them too, in its
            // own words.
            _ => {
                self.at += 1;
                self.out.push_str("(?");
                self.groups.push(Group::default());
                self.last = Last::Nothing;
                Ok(())
            }
        }
    }

    /// An escape outside a class, its `\` already read.
    fn escape(&mut self) -> Result<(), String> {
        let Some(c) = self.next() else {
            return Err("trailing backslash at end of expression".to_string());
        };
        match c {
            'Q' => {
                let rest = self.rest();
                // With no `\E`, the literal runs to the end, through the
                // `)` that anchors the pattern (`^(?:p)$`): the group is
                // never closed.
                let Some(end) = rest.find(r"\E") else {
                    return Err("missing closing ): `\\Q`".to_string());
                };
                self.at += rest[..end].chars().count() + 2;
                let literal = rest[..end].to_string();
                if !literal.is_empty() {
                    self.out.push_str(&regex_syntax::escape(&literal));
                    self.atom(0);
                }
                Ok(())
            }
            'd' => self.class_text(DIGIT, false),
            'D' => self.class_text(DIGIT, true),
            'w' => self.class_text(WORD, false),
            'W' => self.class_text(WORD, true),
            's' => self.class_text(SPACE, false),
            'S' => self.class_text(SPACE, true),
            'b' | 'B' => {
                self.out.push_str(&format!(r"(?-u:\{c})"));
                self.atom(0);
                Ok(())
            }
            'A' | 'z' => {
                self.out.push('\\');
                self.out.push(c);
                self.atom(0);
                Ok(())
            }
            'p' | 'P' => {
                let property = self.property(c)?;
                self.out.push_str(&property);
                self.atom(0);
                Ok(())
            }
            c => {
                let literal = self.character(c)?;
                self.out.push_str(&literal);
                self.atom(0);
                Ok(())
            }
        }
    }

    /// A Perl class outside a class.
    fn class_text(&mut self, ranges: &str, negated: bool) -> Result<(), String> {
        let sign = if negated { "^" } else { "" };
        self.out.push_str(&format!("[{sign}{ranges}]"));
        self.atom(0);
        Ok(())
    }

    /// `\p` or `\P` (the letter given) and its name, as regex writes it:
    /// RE2's `\p{^Greek}` is `\P{Greek}`.
    fn property(&mut self, letter: char) -> Result<String, String> {
        match self.next() {
            Some('{') => {
                let rest = self.rest();
                let Some(end) = rest.find('}') else {
                    return Err(format!(
                        "invalid character class range: `\\{letter}{{{rest}`"
                    ));
                };
                self.at += rest[..end].chars().count() + 1;
                let name = &rest[..end];
                let (letter, name) = match name.strip_prefix('^') {
                    Some(name) => (if letter == 'p' { 'P' } else { 'p' }, name),
                    None => (letter, name),
                };
                Ok(format!("\\{letter}{{{name}}}"))
            }
            Some(name) => Ok(format!("\\{letter}{name}")),
            None => Err(format!("invalid character class range: `\\{letter}`")),
        }
    }

    /// The character an escape `\c` (the `\` and `c` read) names, as
    /// regex writes it: octal and hexadecimal as `\x{..}`, the C escapes
    /// as themselves, punctuation as itself; anything else RE2 refuses.
    fn character(&mut self, c: char) -> Result<String, String> {
        match self.escaped_char(c)? {
            Some(code) => Ok(match char::from_u32(code) {
                Some(literal) => format!(r"\x{{{:X}}}", u32::from(literal)),
                // A surrogate: no UTF-8 text holds one.
                None => r"[^\x{0}-\x{10FFFF}]".to_string(),
            }),
            None => Ok(format!("\\{c}")),
        }
    }

    /// The code point of the escape `\c`, or None for one regex writes as
    /// RE2 does (`\a \f \n \r \t \v`).
    fn escaped_char(&mut self, c: char) -> Result<Option<u32>, String> {
        let invalid = || format!("invalid escape sequence: `\\{c}`");
        let octal = |c: Option<char>| c.filter(|c| ('0'..='7').contains(c));
        match c {
            '1'..='7' if octal(self.peek()).is_none() => Err(invalid()),
            '0'..='7' => {
                let mut code = u32::from(c) - u32::from('0');
                for _ in 0..2 {
                    match octal(self.peek()) {
                        Some(digit) => {
                            code = code * 8 + (u32::from(digit) - u32::from('0'));
                            self.at += 1;
                        }
                        None => break,
                    }
                }
                Ok(Some(code))
            }
            'x' => self.hex().map(Some).ok_or_else(invalid),
            'a' | 'f' | 'n' | 'r' | 't' | 'v' => Ok(None),
            c if c.is_ascii() && !c.is_ascii_alphanumeric() => Ok(Some(u32::from(c))),
            _ => Err(invalid()),
        }
    }

    /// `{H...}` (to U+10FFFF) or two hex digits after `\x`.
    fn hex(&mut self) -> Option<u32> {
        if self.peek() == Some('{') {
            let rest = self.rest();
            let end = rest.find('}')?;
            let digits = &rest[1..end];
            // No digits fail the parse; a sign it would take does not.
            if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let code = u32::from_str_radix(digits, 16)
                .ok()
                .filter(|&c| c <= 0x10FFFF)?;
            self.at += rest[..=end].chars().count();
            return Some(code);
        }
        let (high, low) = (self.peek_at(0)?, self.peek_at(1)?);
        let code = u32::from_str_radix(&format!("{high}{low}"), 16).ok()?;
        if !(high.is_ascii_hexdigit() && low.is_ascii_hexdigit()) {
            return None;
        }
        self.at += 2;
        Some(code)
    }

    /// A class, its `[` already read (regexp/syntax's parseClass): `^`
    /// negating, a `]` first taken as itself, POSIX `[:name:]`, `\p`,
    /// Perl classes, single characters and ranges. Every character is
    /// written as `\x{..}`, so none of regex's class operators (`&&`,
    /// `--`, `~~`, a nested `[`) is ever read.
    fn class(&mut self) -> Result<(), String> {
        let mut out = String::new();
        let negated = self.peek() == Some('^');
        if negated {
            self.at += 1;
        }
        let mut first = true;
        loop {
            // An unclosed class runs out at its next character.
            if self.peek() == Some(']') && !first {
                self.at += 1;
                break;
            }
            first = false;
            let rest = self.rest();
            if let Some(name) = rest.strip_prefix("[:") {
                if let Some(end) = name.find(":]") {
                    let class = name[..end].trim_start_matches('^');
                    if !POSIX.contains(&class) {
                        return Err(format!(
                            "invalid character class range: `[:{}:]`",
                            &name[..end]
                        ));
                    }
                    let posix = &rest[..end + 4];
                    self.at += posix.chars().count();
                    out.push_str(posix);
                    continue;
                }
            }
            if rest.starts_with('\\') {
                let perl = match rest.chars().nth(1) {
                    Some('d') => Some(DIGIT.to_string()),
                    Some('D') => Some(format!("[^{DIGIT}]")),
                    Some('w') => Some(WORD.to_string()),
                    Some('W') => Some(format!("[^{WORD}]")),
                    Some('s') => Some(SPACE.to_string()),
                    Some('S') => Some(format!("[^{SPACE}]")),
                    _ => None,
                };
                if let Some(perl) = perl {
                    self.at += 2;
                    out.push_str(&perl);
                    continue;
                }
                if let Some(letter @ ('p' | 'P')) = rest.chars().nth(1) {
                    self.at += 2;
                    out.push_str(&self.property(letter)?);
                    continue;
                }
            }
            let low = self.class_char()?;
            let high = match (self.peek(), self.peek_at(1)) {
                (Some('-'), Some(next)) if next != ']' => {
                    self.at += 1;
                    let high = self.class_char()?;
                    if high < low {
                        return Err("invalid character class range".to_string());
                    }
                    high
                }
                _ => low,
            };
            out.push_str(&class_range(low, high));
        }
        // regex reads `[]` as unclosed: a class of nothing (only
        // surrogates) is written as one.
        let class = match (out.is_empty(), negated) {
            (true, false) => r"[^\x{0}-\x{10FFFF}]".to_string(),
            (true, true) => r"[\x{0}-\x{10FFFF}]".to_string(),
            (false, false) => format!("[{out}]"),
            (false, true) => format!("[^{out}]"),
        };
        self.out.push_str(&class);
        self.atom(0);
        Ok(())
    }

    /// One character in a class: itself, or an escape.
    fn class_char(&mut self) -> Result<u32, String> {
        match self.next() {
            None => Err("missing closing ]".to_string()),
            Some('\\') => {
                let Some(c) = self.next() else {
                    return Err("missing closing ]".to_string());
                };
                match self.escaped_char(c)? {
                    Some(code) => Ok(code),
                    None => Ok(match c {
                        'a' => 0x07,
                        'f' => 0x0C,
                        'n' => 0x0A,
                        'r' => 0x0D,
                        't' => 0x09,
                        _ => 0x0B,
                    }),
                }
            }
            Some(c) => Ok(u32::from(c)),
        }
    }
}

/// The class item for `low` to `high`, surrogates left out (no UTF-8
/// text holds one).
fn class_range(low: u32, high: u32) -> String {
    let item = |low: u32, high: u32| match low == high {
        true => format!(r"\x{{{low:X}}}"),
        false => format!(r"\x{{{low:X}}}-\x{{{high:X}}}"),
    };
    let (below, above) = (low.min(0xD7FF), high.max(0xE000));
    match (low < 0xD800, high > 0xDFFF) {
        (true, true) => format!("{}{}", item(low, below), item(above, high)),
        (true, false) => item(low, high.min(0xD7FF)),
        (false, true) => item(low.max(0xE000), high),
        (false, false) => String::new(),
    }
}
