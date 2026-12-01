//! The syntax tree the lowering reads: the part of mvdan.cc/sh's tree Go
//! ltk's lowering reads, which brush's is converted into (`convert`). Its
//! words keep mvdan's shape (a literal keeps its backslashes, a `$'...'`
//! its escapes), so the expander can answer as mvdan's does.
//!
//! `&&`/`||` chains and pipelines are flat lists, not mvdan's binary tree,
//! so a long chain is no deep tree: the lowering gives the same graph.

/// One statement: a command, its redirects, and whether a trailing `&`
/// backgrounds it.
#[derive(Clone, Debug)]
pub(crate) struct Stmt {
    pub(crate) cmd: Cmd,
    pub(crate) redirs: Vec<Redir>,
    pub(crate) background: bool,
}

/// How a statement of an `&&`/`||` chain joins the one before it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Join {
    And,
    Or,
}

#[derive(Clone, Debug)]
pub(crate) enum Cmd {
    /// No command word: a bare redirection.
    None,
    Call(Call),
    /// A chain: its first statement, then each joined by `&&` or `||`.
    Chain(Box<Stmt>, Vec<(Join, Stmt)>),
    /// Two or more statements joined by `|` or `|&`.
    Pipe(Vec<Stmt>),
    /// `{ ...; }`, which shares the enclosing scope.
    Block(Vec<Stmt>),
    /// `( ... )`, which has a scope of its own.
    Subshell(Vec<Stmt>),
    /// A declaration builtin (`export`, `declare`, ...): mvdan's
    /// DeclClause, which Go walks as a compound. The port also records its
    /// assignments (a closed gap).
    Decl(Vec<DeclArg>),
    /// Anything else (if, for, while, case, a function, `[[ ]]`, `(( ))`,
    /// `time`, coproc): Go walks it for the calls inside; these are its
    /// parts in the walk's order.
    Compound(Vec<Item>),
}

/// One part of a compound, in mvdan's walk order.
#[derive(Clone, Debug)]
pub(crate) enum Item {
    Stmt(Stmt),
    Word(Word),
    Arith(Arith),
}

/// One argument of a declaration builtin.
#[derive(Clone, Debug)]
pub(crate) enum DeclArg {
    /// A word that is no assignment: an option such as `-a`, or a name.
    Word(Word),
    Assign(Assign),
}

/// A simple command: its assignment prefixes and its words.
#[derive(Clone, Debug, Default)]
pub(crate) struct Call {
    pub(crate) assigns: Vec<Assign>,
    pub(crate) args: Vec<Word>,
}

/// `name=value`, `name+=value`, `name=(elements)` or `name[i]=value`.
#[derive(Clone, Debug)]
pub(crate) struct Assign {
    pub(crate) name: String,
    pub(crate) append: bool,
    pub(crate) index: Option<Word>,
    pub(crate) value: Option<Word>,
    /// An array's elements, each with its index when written `[i]=v`.
    pub(crate) array: Option<Vec<(Option<Word>, Word)>>,
}

#[derive(Clone, Debug)]
pub(crate) struct Redir {
    pub(crate) op: &'static str,
    pub(crate) target: Option<Word>,
    /// A here-document's body: a word whose expansions run when its
    /// delimiter is unquoted, and literal text when it is quoted.
    pub(crate) heredoc: Option<Heredoc>,
}

#[derive(Clone, Debug)]
pub(crate) enum Heredoc {
    Expanded(Word),
    Literal,
}

pub(crate) type Word = Vec<Part>;

/// One part of a word, as mvdan's word parts.
#[derive(Clone, Debug)]
pub(crate) enum Part {
    /// Unquoted text, its backslashes kept (mvdan's Lit).
    Lit(String),
    /// `'...'`; `$'...'` (dollar), its escapes still to decode.
    Sgl {
        text: String,
        dollar: bool,
    },
    Dbl(Vec<Part>),
    Param(Box<ParamExp>),
    CmdSubst(Vec<Stmt>),
    ProcSubst(Vec<Stmt>),
    Arith(Arith),
    /// An extended glob: `?(`, `*(`, `+(`, `@(` or `!(`, its pattern and
    /// the `)`.
    ExtGlob(char, String),
}

/// An arithmetic expression: its operators and its operands, each operand
/// a word to expand (as mvdan's arithmetic is a tree of words).
#[derive(Clone, Debug)]
pub(crate) struct Arith(pub(crate) Vec<ArithTok>);

#[derive(Clone, Debug)]
pub(crate) enum ArithTok {
    Op(&'static str),
    Operand(Word),
}

/// A parameter expansion.
#[derive(Clone, Debug)]
pub(crate) struct ParamExp {
    /// The parameter: a name, a digit string or a special character.
    pub(crate) name: String,
    pub(crate) index: Option<Index>,
    /// `${#x}`.
    pub(crate) length: bool,
    /// `${!x}`.
    pub(crate) excl: bool,
    pub(crate) op: Option<ParamOp>,
}

#[derive(Clone, Debug)]
pub(crate) enum Index {
    /// `[@]` (`star` false) or `[*]`.
    All {
        star: bool,
    },
    Expr(Arith),
}

#[derive(Clone, Debug)]
pub(crate) enum ParamOp {
    Exp(ExpOp, Word),
    Slice(Arith, Option<Arith>),
    Repl {
        all: bool,
        orig: Word,
        with: Option<Word>,
    },
    /// An expansion mvdan refuses to expand (`${x@P}`-like transforms it
    /// does not take, or brush's own extensions): the literal fallback.
    Unsupported,
}

/// The operators of `${x<op>word}`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum ExpOp {
    AlternateUnset,
    AlternateUnsetOrNull,
    DefaultUnset,
    DefaultUnsetOrNull,
    ErrorUnset,
    ErrorUnsetOrNull,
    AssignUnset,
    AssignUnsetOrNull,
    RemSmallSuffix,
    RemLargeSuffix,
    RemSmallPrefix,
    RemLargePrefix,
    UpperFirst,
    UpperAll,
    LowerFirst,
    LowerAll,
    /// `${x@Q}` and the like: the letter.
    Other(char),
}
