//! A parser-neutral mini-AST shaped like the subset of mvdan.cc/sh's AST that
//! ltk's Go lowering (frontend/shell/shell.go) actually reads. Each candidate
//! parser only has to convert into this; the lowering and the expander are
//! shared, so differences against the Go oracle isolate to the conversion
//! (i.e. to what the candidate's AST kept).

#[derive(Debug, Clone)]
pub struct NStmt {
    pub cmd: NCmd,
    pub redirs: Vec<NRedir>,
    pub background: bool,
}

#[derive(Debug, Clone)]
pub enum NCmd {
    /// mvdan: Stmt.Cmd == nil (a bare redirection).
    None,
    /// mvdan: *syntax.CallExpr.
    Call(NCall),
    /// mvdan: *syntax.BinaryCmd.
    Binary(BinOp, Box<NStmt>, Box<NStmt>),
    /// mvdan: *syntax.Block.
    Block(Vec<NStmt>),
    /// mvdan: *syntax.Subshell.
    Subshell(Vec<NStmt>),
    /// mvdan: anything else, which the Go code flattens with syntax.Walk,
    /// stopping at each CallExpr. The converter performs that walk.
    Compound(Vec<NCall>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Pipe,
    And,
    Or,
}

#[derive(Debug, Clone, Default)]
pub struct NCall {
    pub assigns: Vec<(String, Option<NWord>)>,
    pub args: Vec<NWord>,
}

#[derive(Debug, Clone)]
pub struct NRedir {
    pub op: String,
    pub target: Option<NWord>,
}

pub type NWord = Vec<WPart>;

#[derive(Debug, Clone)]
pub enum WPart {
    /// Unquoted literal text, escapes already removed.
    Lit(String),
    /// Single-quoted / $'..'-decoded text: literal, never split.
    Quoted(String),
    Dbl(Vec<WPart>),
    Param(Param),
    Subst(Vec<NStmt>),
    ProcSubst(Vec<NStmt>),
    Arith(String),
    /// `~` / `~user` at word start.
    Tilde(Option<String>),
    /// Something the spike expander does not model; forces the literal
    /// fallback exactly as an mvdan expansion error would.
    Unsupported(String),
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub op: ParamOp,
    pub colon: bool,
    pub arg: Option<NWord>,
}

#[derive(Debug, Clone)]
pub enum ParamOp {
    Plain,
    Len,
    Default,
    Assign,
    Alt,
    Error,
    TrimSuffix { longest: bool },
    TrimPrefix { longest: bool },
    Replace { all: bool, repl: Option<NWord> },
    Substr { offset: String, len: Option<String> },
    Other,
}

/// Process a POSIX unquoted literal's backslashes (`\x` -> `x`, `\<newline>` -> "").
pub fn unescape_unquoted(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('\n') => {}
                Some(n) => out.push(n),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Backslashes inside double quotes only escape $ ` " \ and newline.
pub fn unescape_dquoted(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.peek() {
                Some('\n') => {
                    it.next();
                }
                Some(&n) if matches!(n, '$' | '`' | '"' | '\\') => {
                    out.push(n);
                    it.next();
                }
                _ => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Decode the body of a `$'...'` string.
pub fn decode_ansi_c(s: &str) -> String {
    let mut out = String::new();
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c != '\\' || i + 1 >= b.len() {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        let e = b[i];
        i += 1;
        match e {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'a' => out.push('\x07'),
            'b' => out.push('\x08'),
            'e' | 'E' => out.push('\x1b'),
            'f' => out.push('\x0c'),
            'v' => out.push('\x0b'),
            '\\' => out.push('\\'),
            '\'' => out.push('\''),
            '"' => out.push('"'),
            '?' => out.push('?'),
            'x' => {
                let mut v = 0u32;
                let mut n = 0;
                while n < 2 && i < b.len() && b[i].is_ascii_hexdigit() {
                    v = v * 16 + b[i].to_digit(16).unwrap();
                    i += 1;
                    n += 1;
                }
                out.push(char::from_u32(v).unwrap_or('?'));
            }
            '0'..='7' => {
                let mut v = e.to_digit(8).unwrap();
                let mut n = 1;
                while n < 3 && i < b.len() && b[i].is_digit(8) {
                    v = v * 8 + b[i].to_digit(8).unwrap();
                    i += 1;
                    n += 1;
                }
                out.push(char::from_u32(v).unwrap_or('?'));
            }
            other => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

/// The commands mvdan parses as a DeclClause rather than a CallExpr.
pub fn is_decl_builtin(w: &str) -> bool {
    matches!(w, "declare" | "local" | "export" | "readonly" | "typeset" | "nameref")
}
