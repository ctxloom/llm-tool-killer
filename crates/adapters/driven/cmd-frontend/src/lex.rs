//! The lexer (Go's `cmd.go` lexer): bytes in, tokens out.
//!
//! - quoting: `"..."` is one segment, quotes stripped, and an unterminated
//!   one keeps the rest of the line literal, as cmd.exe does;
//! - escaping: `^` makes the next character literal, and at the end of a
//!   line is a continuation (the caret and the line break both vanish);
//! - `%VAR%` stays part of the word, unexpanded;
//! - redirections `>`, `>>`, `<`, `2>`, `2>&1` are tokens, their one-digit
//!   handle dropped from the word before them.

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Token {
    Word(String),
    /// `&&`.
    And,
    /// `||`.
    Or,
    /// `&` or a newline.
    Seq,
    /// `|`.
    Pipe,
    LParen,
    RParen,
    /// The operator's text.
    Redirect(String),
}

impl Token {
    /// The token as written, for a refusal to name.
    pub(crate) fn text(&self) -> String {
        match self {
            Token::Word(text) | Token::Redirect(text) => text.clone(),
            Token::And => "&&".to_string(),
            Token::Or => "||".to_string(),
            Token::Seq => "&".to_string(),
            Token::Pipe => "|".to_string(),
            Token::LParen => "(".to_string(),
            Token::RParen => ")".to_string(),
        }
    }
}

pub(crate) fn lex(src: &str) -> Vec<Token> {
    let mut lexer = Lexer {
        s: src.as_bytes(),
        i: 0,
        tokens: Vec::new(),
        word: Vec::new(),
        has_word: false,
    };
    lexer.run();
    lexer.tokens
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
    tokens: Vec<Token>,
    word: Vec<u8>,
    has_word: bool,
}

impl Lexer<'_> {
    fn flush(&mut self) {
        if self.has_word {
            let word = std::mem::take(&mut self.word);
            self.tokens
                .push(Token::Word(String::from_utf8_lossy(&word).into_owned()));
            self.has_word = false;
        }
    }

    fn add(&mut self, byte: u8) {
        self.word.push(byte);
        self.has_word = true;
    }

    /// Appends a non-word token, ending the word before it first so it
    /// keeps its place: every operator ends the word before it.
    fn emit(&mut self, token: Token) {
        self.flush();
        self.tokens.push(token);
    }

    fn run(&mut self) {
        while self.i < self.s.len() {
            match self.s[self.i] {
                b'^' => self.caret(),
                b'"' => self.quoted(),
                b' ' | b'\t' | b'\r' => {
                    self.flush();
                    self.i += 1;
                }
                b'\n' => {
                    self.emit(Token::Seq);
                    self.i += 1;
                }
                b'&' => self.pair(b'&', Token::And, Token::Seq),
                b'|' => self.pair(b'|', Token::Or, Token::Pipe),
                b'(' => {
                    self.emit(Token::LParen);
                    self.i += 1;
                }
                b')' => {
                    self.emit(Token::RParen);
                    self.i += 1;
                }
                b'>' | b'<' => self.redirect(),
                b'%' => {
                    if !self.percent() {
                        self.add(b'%');
                        self.i += 1;
                    }
                }
                byte => {
                    self.add(byte);
                    self.i += 1;
                }
            }
        }
        self.flush();
    }

    /// `^`: the next character is literal, except at the end of a line,
    /// where cmd reads a LINE CONTINUATION: the caret and the break both
    /// vanish and the word carries on. Escaping the newline into the word
    /// would make `git^<nl> push` lower to argv[0] `git\n`, which no rule
    /// for `git push` matches though cmd.exe runs it. A `^` with nothing
    /// after it has nothing to escape.
    fn caret(&mut self) {
        let rest = &self.s[self.i + 1..];
        match rest {
            [] => self.i += 1,
            [b'\n', ..] => self.i += 2,
            [b'\r', b'\n', ..] => self.i += 3,
            [next, ..] => {
                self.add(*next);
                self.i += 2;
            }
        }
    }

    /// A `"..."` segment, quotes stripped, until the next quote or the end.
    fn quoted(&mut self) {
        self.has_word = true;
        self.i += 1;
        while self.i < self.s.len() && self.s[self.i] != b'"' {
            if self.s[self.i] == b'%' && self.percent() {
                continue;
            }
            self.word.push(self.s[self.i]);
            self.i += 1;
        }
        if self.i < self.s.len() {
            self.i += 1; // the closing quote
        }
    }

    /// A `%VAR%` run, kept literally (cmd's value resolution is out of
    /// scope); false when there is no closing `%`.
    fn percent(&mut self) -> bool {
        let Some(offset) = self.s[self.i + 1..].iter().position(|&b| b == b'%') else {
            return false;
        };
        let end = self.i + offset + 2;
        self.word.extend_from_slice(&self.s[self.i..end]);
        self.has_word = true;
        self.i = end;
        true
    }

    /// A doubled operator (`&&`) or its single form.
    fn pair(&mut self, byte: u8, double: Token, single: Token) {
        if self.s.get(self.i + 1) == Some(&byte) {
            self.emit(double);
            self.i += 2;
        } else {
            self.emit(single);
            self.i += 1;
        }
    }

    /// A redirection operator, the file-descriptor digit before it dropped
    /// from the word so it does not leak into argv.
    fn redirect(&mut self) {
        self.drop_fd_prefix();
        let c = self.s[self.i];
        let mut op = vec![c];
        self.i += 1;
        if c == b'>' && self.s.get(self.i) == Some(&b'>') {
            op.push(b'>');
            self.i += 1;
        }
        if self.s.get(self.i) == Some(&b'&') {
            op.push(b'&');
            self.i += 1;
        }
        self.emit(Token::Redirect(String::from_utf8_lossy(&op).into_owned()));
    }

    /// cmd reads exactly ONE digit before a redirection as the handle:
    /// `foo 123>out` runs foo with `12` and redirects handle 3. Taking the
    /// whole word lost a real argument when it was all digits, and kept a
    /// handle digit when it was not.
    fn drop_fd_prefix(&mut self) {
        if !self.has_word || !self.word.last().is_some_and(u8::is_ascii_digit) {
            return;
        }
        self.word.pop();
        if self.word.is_empty() {
            self.has_word = false;
        }
    }
}
