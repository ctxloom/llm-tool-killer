//! brush-parser's tree converted into the one the lowering reads
//! (`syntax`): brush keeps words as raw text, so each word is parsed again
//! (`word::parse`) and each substitution's body again as a program, the
//! converter recursing over three parsers, its depth counted.
//!
//! Where brush and mvdan disagree, this answers as mvdan does:
//! - `( (` is two subshells, not arithmetic (mitigation 1, brush #1526);
//! - `|&` adds no `2>&1` of its own;
//! - a lone `\r` separates words, and `\r\n` is a newline;
//! - an extended glob is its own word part;
//! - under sh (mvdan's POSIX), a declaration builtin, `let`, `[[`, `time`
//!   and `$'...'` are plain words, and the bash-only expansions are
//!   refused.

use brush_parser::ast;
use brush_parser::word::{
    self as bw, Parameter, ParameterExpr, ParameterTestType, ParameterTransformOp,
    SpecialParameter, SubstringMatchKind, WordPiece, WordPieceWithSource,
};
use brush_parser::ParserOptions;

use crate::scan;
use crate::syntax::{
    Arith, ArithTok, Assign, Call, Cmd, DeclArg, ExpOp, Heredoc, Index, Item, Join, ParamExp,
    ParamOp, Part, Redir, Stmt, Word,
};
use crate::NESTING_LIMIT;

/// The grammar a command line is read in: mvdan's POSIX for sh, its bash
/// for bash (and, by ruling L4, for zsh and mksh).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Dialect {
    Posix,
    Bash,
}

/// Why a command line was not converted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Syntax(String),
    TooDeep,
}

type R<T> = Result<T, Refusal>;

/// The commands mvdan reads as a declaration (DeclClause) in bash.
fn is_declaration(word: &str) -> bool {
    matches!(
        word,
        "declare" | "local" | "export" | "readonly" | "typeset" | "nameref"
    )
}

/// A converter for one dialect.
pub(crate) struct Converter {
    dialect: Dialect,
    options: ParserOptions,
}

impl Converter {
    pub(crate) fn new(dialect: Dialect) -> Converter {
        let posix = dialect == Dialect::Posix;
        Converter {
            dialect,
            options: ParserOptions {
                enable_extended_globbing: !posix,
                posix_mode: posix,
                sh_mode: posix,
                // A tilde is expanded as mvdan expands it, by the expander.
                tilde_expansion_at_word_start: false,
                tilde_expansion_after_colon: false,
                ..ParserOptions::default()
            },
        }
    }

    /// `src`, a whole program, at `depth` levels of nesting.
    pub(crate) fn program(&self, src: &str, depth: usize) -> R<Vec<Stmt>> {
        let mut tokens =
            brush_parser::tokenize_str_with_options(src, &self.options.tokenizer_options())
                .map_err(|e| Refusal::Syntax(e.to_string()))?;
        self.reread(&mut tokens)?;
        if depth + scan::structural_depth(&tokens) > NESTING_LIMIT {
            return Err(Refusal::TooDeep);
        }
        let program = brush_parser::parse_tokens(&tokens, &self.options)
            .map_err(|e| Refusal::Syntax(e.to_string()))?;
        let chars: Vec<char> = src.chars().collect();
        let at = At {
            converter: self,
            src: &chars,
            depth,
        };
        let mut stmts = Vec::new();
        for list in &program.complete_commands {
            stmts.extend(at.list(list)?);
        }
        Ok(stmts)
    }
}

impl Converter {
    /// Where mvdan's grammar and brush's differ on a token: under bash a
    /// `select` loop, which brush does not take, is read as the `for`
    /// loop it lowers as (Go walks both alike); under sh, `function` and
    /// `&>`, which mvdan's POSIX refuses, are refused.
    fn reread(&self, tokens: &mut [brush_parser::Token]) -> R<()> {
        use brush_parser::Token;
        let mut command_start = true;
        for i in 0..tokens.len() {
            let starts = command_start;
            command_start = match &tokens[i] {
                Token::Operator(op, _) => !matches!(
                    op.as_str(),
                    "<" | ">"
                        | ">>"
                        | "<<"
                        | "<<-"
                        | "<&"
                        | ">&"
                        | "<>"
                        | ">|"
                        | "<<<"
                        | "&>"
                        | "&>>"
                ),
                Token::Word(w, _) => matches!(
                    w.as_str(),
                    "do" | "then"
                        | "else"
                        | "elif"
                        | "{"
                        | "}"
                        | "!"
                        | "if"
                        | "while"
                        | "until"
                        | "time"
                ),
            };
            match (&tokens[i], self.dialect) {
                (Token::Word(w, span), Dialect::Bash) if starts && w == "select" => {
                    tokens[i] = Token::Word("for".to_string(), span.clone());
                }
                // `function f {` or `function f (`: a declaration mvdan's
                // POSIX refuses (`function body` is a command).
                (Token::Word(w, _), Dialect::Posix) if starts && w == "function" => {
                    let body = |t: Option<&Token>| match t {
                        Some(Token::Word(w, _)) => w == "{",
                        Some(Token::Operator(op, _)) => op == "(",
                        None => false,
                    };
                    if matches!(tokens.get(i + 1), Some(Token::Word(..))) && body(tokens.get(i + 2))
                    {
                        return Err(Refusal::Syntax(
                            "the function builtin is a bash feature".into(),
                        ));
                    }
                }
                (Token::Operator(amp, at), Dialect::Posix) if amp == "&" => {
                    if let Some(Token::Operator(redirect, next)) = tokens.get(i + 1) {
                        if redirect.starts_with('>') && next.start.index == at.end.index {
                            return Err(Refusal::Syntax(
                                "`&>` redirects are a bash feature".into(),
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
impl Converter {
    /// An arithmetic expression's text lexed and checked, as the
    /// converter does for `$(( ))`.
    pub(crate) fn arith_for_test(&self, text: &str) -> R<Arith> {
        At {
            converter: self,
            src: &[],
            depth: 0,
        }
        .arith(text)
    }
}

/// Converting one program's tree: its source (for the spans brush
/// gives) and how deep it is nested.
struct At<'c> {
    converter: &'c Converter,
    src: &'c [char],
    depth: usize,
}

impl<'c> At<'c> {
    fn posix(&self) -> bool {
        self.converter.dialect == Dialect::Posix
    }

    fn options(&self) -> &ParserOptions {
        &self.converter.options
    }

    /// A nested construct's own conversion, one level deeper.
    fn deeper(&self) -> R<usize> {
        if self.depth + 1 > NESTING_LIMIT {
            return Err(Refusal::TooDeep);
        }
        Ok(self.depth + 1)
    }

    /// This program one level deeper: a construct nested in it.
    fn inner(&self) -> R<At<'c>> {
        Ok(At {
            converter: self.converter,
            src: self.src,
            depth: self.deeper()?,
        })
    }

    /// A program nested in this one (a substitution's body).
    fn nested_program(&self, src: &str) -> R<Vec<Stmt>> {
        self.converter.program(src, self.deeper()?)
    }

    fn list(&self, list: &ast::CompoundList) -> R<Vec<Stmt>> {
        list.0
            .iter()
            .map(|ast::CompoundListItem(and_or, sep)| {
                let mut stmt = self.and_or(and_or)?;
                stmt.background = matches!(sep, ast::SeparatorOperator::Async);
                Ok(stmt)
            })
            .collect()
    }

    fn and_or(&self, and_or: &ast::AndOrList) -> R<Stmt> {
        let first = self.pipeline(&and_or.first)?;
        if and_or.additional.is_empty() {
            return Ok(first);
        }
        let rest = and_or
            .additional
            .iter()
            .map(|a| {
                Ok(match a {
                    ast::AndOr::And(p) => (Join::And, self.pipeline(p)?),
                    ast::AndOr::Or(p) => (Join::Or, self.pipeline(p)?),
                })
            })
            .collect::<R<Vec<_>>>()?;
        Ok(stmt(Cmd::Chain(Box::new(first), rest)))
    }

    fn pipeline(&self, pipeline: &ast::Pipeline) -> R<Stmt> {
        let mut stmts = pipeline
            .seq
            .iter()
            .map(|c| self.command(c))
            .collect::<R<Vec<_>>>()?;
        let piped = if stmts.len() == 1 {
            stmts.remove(0)
        } else {
            stmt(Cmd::Pipe(stmts))
        };
        if pipeline.timed.is_some() {
            // mvdan's TimeClause, walked for its calls.
            return Ok(stmt(Cmd::Compound(vec![Item::Stmt(piped)])));
        }
        Ok(piped)
    }

    fn command(&self, command: &ast::Command) -> R<Stmt> {
        match command {
            ast::Command::Simple(simple) => self.simple(simple),
            ast::Command::Compound(compound, redirects) => {
                let redirs = self.redirects(redirects.as_ref())?;
                let cmd = self.compound(compound)?;
                Ok(Stmt {
                    cmd,
                    redirs,
                    background: false,
                })
            }
            ast::Command::Function(f) => {
                let inner = self.inner()?;
                let body = Stmt {
                    cmd: inner.compound(&f.body.0)?,
                    redirs: inner.redirects(f.body.1.as_ref())?,
                    background: false,
                };
                Ok(stmt(Cmd::Compound(vec![Item::Stmt(body)])))
            }
            ast::Command::ExtendedTest(test, redirects) => {
                let mut items = Vec::new();
                self.test_words(&test.expr, &mut items)?;
                Ok(Stmt {
                    cmd: Cmd::Compound(items),
                    redirs: self.redirects(redirects.as_ref())?,
                    background: false,
                })
            }
        }
    }

    fn test_words(&self, expr: &ast::ExtendedTestExpr, items: &mut Vec<Item>) -> R<()> {
        use ast::ExtendedTestExpr as E;
        // An explicit stack: the expression's parentheses are counted in
        // the structural depth, but `&&` chains are not.
        let mut stack = vec![expr];
        while let Some(e) = stack.pop() {
            match e {
                E::And(a, b) | E::Or(a, b) => {
                    stack.push(b);
                    stack.push(a);
                }
                E::Not(a) | E::Parenthesized(a) => stack.push(a),
                E::UnaryTest(_, w) => items.push(Item::Word(self.word(&w.value)?)),
                E::BinaryTest(_, a, b) => {
                    items.push(Item::Word(self.word(&a.value)?));
                    items.push(Item::Word(self.word(&b.value)?));
                }
            }
        }
        Ok(())
    }

    fn compound(&self, compound: &ast::CompoundCommand) -> R<Cmd> {
        use ast::CompoundCommand as C;
        let me = &self.inner()?;
        Ok(match compound {
            C::BraceGroup(b) => Cmd::Block(me.list(&b.list)?),
            C::Subshell(s) => Cmd::Subshell(me.list(&s.list)?),
            C::Arithmetic(a) => me.arithmetic_command(a)?,
            C::ArithmeticForClause(f) => {
                if self.posix() {
                    return Err(Refusal::Syntax("c-style fors are a bash feature".into()));
                }
                let mut items = Vec::new();
                for e in [&f.initializer, &f.condition, &f.updater]
                    .into_iter()
                    .flatten()
                {
                    items.push(Item::Arith(me.arith(&e.value)?));
                }
                items.extend(me.list(&f.body.list)?.into_iter().map(Item::Stmt));
                Cmd::Compound(items)
            }
            C::ForClause(f) => {
                let mut items = Vec::new();
                for w in f.values.iter().flatten() {
                    items.push(Item::Word(me.word(&w.value)?));
                }
                items.extend(me.list(&f.body.list)?.into_iter().map(Item::Stmt));
                Cmd::Compound(items)
            }
            C::CaseClause(c) => {
                let mut items = vec![Item::Word(me.word(&c.value.value)?)];
                for case in &c.cases {
                    for p in &case.patterns {
                        items.push(Item::Word(me.word(&p.value)?));
                    }
                    if let Some(list) = &case.cmd {
                        items.extend(me.list(list)?.into_iter().map(Item::Stmt));
                    }
                }
                Cmd::Compound(items)
            }
            C::IfClause(i) => {
                let mut items: Vec<Item> =
                    me.list(&i.condition)?.into_iter().map(Item::Stmt).collect();
                items.extend(me.list(&i.then)?.into_iter().map(Item::Stmt));
                for e in i.elses.iter().flatten() {
                    if let Some(c) = &e.condition {
                        items.extend(me.list(c)?.into_iter().map(Item::Stmt));
                    }
                    items.extend(me.list(&e.body)?.into_iter().map(Item::Stmt));
                }
                Cmd::Compound(items)
            }
            C::WhileClause(w) | C::UntilClause(w) => {
                let mut items: Vec<Item> = me.list(&w.0)?.into_iter().map(Item::Stmt).collect();
                items.extend(me.list(&w.1.list)?.into_iter().map(Item::Stmt));
                Cmd::Compound(items)
            }
            C::Coprocess(c) => {
                let body = me.command(&c.body)?;
                Cmd::Compound(vec![Item::Stmt(body)])
            }
        })
    }

    /// `(( expr ))`, or, when its source opens with two separate
    /// parentheses (`( (`), the two subshells bash and mvdan read it as
    /// (mitigation 1). Under sh, `((` is always two subshells.
    fn arithmetic_command(&self, a: &ast::ArithmeticCommand) -> R<Cmd> {
        let (start, end) = (a.loc.start.index, a.loc.end.index);
        let spaced = self.src.get(start) == Some(&'(') && self.src.get(start + 1) != Some(&'(');
        if spaced || self.posix() {
            if start + 1 >= end || end > self.src.len() || self.src[end - 1] != ')' {
                return Err(Refusal::Syntax("unbalanced subshell".into()));
            }
            let body: String = self.src[start + 1..end - 1].iter().collect();
            return Ok(Cmd::Subshell(self.converter.program(&body, self.depth)?));
        }
        Ok(Cmd::Compound(vec![Item::Arith(self.arith(&a.expr.value)?)]))
    }

    fn simple(&self, simple: &ast::SimpleCommand) -> R<Stmt> {
        let name = simple.word_or_name.as_ref().map(|w| w.value.as_str());
        if !self.posix() && name.is_some_and(is_declaration) {
            return self.declaration(simple);
        }
        if !self.posix() && name == Some("let") {
            let mut items = Vec::new();
            for it in simple.suffix.iter().flat_map(|s| s.0.iter()) {
                if let ast::CommandPrefixOrSuffixItem::Word(w)
                | ast::CommandPrefixOrSuffixItem::AssignmentWord(_, w) = it
                {
                    items.push(Item::Arith(self.arith(&w.value)?));
                }
            }
            return Ok(stmt(Cmd::Compound(items)));
        }
        let mut call = Call::default();
        let mut redirs = Vec::new();
        for item in simple.prefix.iter().flat_map(|p| p.0.iter()) {
            match item {
                // mvdan's POSIX has no `+=`: the word is a command's.
                ast::CommandPrefixOrSuffixItem::AssignmentWord(a, w)
                    if self.posix() && a.append =>
                {
                    call.args.extend(self.words(&w.value)?);
                }
                ast::CommandPrefixOrSuffixItem::AssignmentWord(a, _) => {
                    call.assigns.push(self.assign(a)?);
                }
                ast::CommandPrefixOrSuffixItem::IoRedirect(r) => {
                    if let Some(r) = self.redirect(r)? {
                        redirs.push(r);
                    }
                }
                ast::CommandPrefixOrSuffixItem::Word(w) => call.args.extend(self.words(&w.value)?),
                ast::CommandPrefixOrSuffixItem::ProcessSubstitution(kind, s) => {
                    call.args.push(vec![self.process_substitution(kind, s)?]);
                }
            }
        }
        if let Some(w) = &simple.word_or_name {
            call.args.extend(self.words(&w.value)?);
        }
        for item in simple.suffix.iter().flat_map(|s| s.0.iter()) {
            match item {
                ast::CommandPrefixOrSuffixItem::IoRedirect(r) => {
                    if let Some(r) = self.redirect(r)? {
                        redirs.push(r);
                    }
                }
                ast::CommandPrefixOrSuffixItem::Word(w)
                | ast::CommandPrefixOrSuffixItem::AssignmentWord(_, w) => {
                    call.args.extend(self.words(&w.value)?);
                }
                ast::CommandPrefixOrSuffixItem::ProcessSubstitution(kind, s) => {
                    call.args.push(vec![self.process_substitution(kind, s)?]);
                }
            }
        }
        let cmd = if call.args.is_empty() && call.assigns.is_empty() {
            Cmd::None
        } else {
            Cmd::Call(call)
        };
        Ok(Stmt {
            cmd,
            redirs,
            background: false,
        })
    }

    fn declaration(&self, simple: &ast::SimpleCommand) -> R<Stmt> {
        let mut args = Vec::new();
        for item in simple.suffix.iter().flat_map(|s| s.0.iter()) {
            match item {
                ast::CommandPrefixOrSuffixItem::Word(w) => {
                    args.extend(self.words(&w.value)?.into_iter().map(DeclArg::Word));
                }
                ast::CommandPrefixOrSuffixItem::AssignmentWord(a, _) => {
                    args.push(DeclArg::Assign(self.assign(a)?));
                }
                ast::CommandPrefixOrSuffixItem::IoRedirect(_) => {}
                ast::CommandPrefixOrSuffixItem::ProcessSubstitution(kind, s) => {
                    args.push(DeclArg::Word(vec![self.process_substitution(kind, s)?]));
                }
            }
        }
        // Assignment prefixes (`X=1 export Y=2`) are walked as Go walks
        // the clause; mvdan keeps none.
        Ok(stmt(Cmd::Decl(args)))
    }

    fn process_substitution(
        &self,
        _kind: &ast::ProcessSubstitutionKind,
        s: &ast::SubshellCommand,
    ) -> R<Part> {
        if self.posix() {
            return Err(Refusal::Syntax(
                "process substitutions are a bash feature".into(),
            ));
        }
        Ok(Part::ProcSubst(self.inner()?.list(&s.list)?))
    }

    fn assign(&self, a: &ast::Assignment) -> R<Assign> {
        let posix_array = matches!(a.value, ast::AssignmentValue::Array(_))
            || matches!(a.name, ast::AssignmentName::ArrayElementName(..));
        if self.posix() && posix_array {
            return Err(Refusal::Syntax("arrays are a bash feature".into()));
        }
        let (name, index) = match &a.name {
            ast::AssignmentName::VariableName(n) => (n.clone(), None),
            ast::AssignmentName::ArrayElementName(n, i) => (n.clone(), Some(self.word(i)?)),
        };
        let (value, array) = match &a.value {
            ast::AssignmentValue::Scalar(w) => (Some(self.word(&w.value)?), None),
            ast::AssignmentValue::Array(elements) => {
                let mut array = Vec::new();
                for (index, value) in elements {
                    let index = index.as_ref().map(|i| self.word(&i.value)).transpose()?;
                    array.push((index, self.word(&value.value)?));
                }
                (None, Some(array))
            }
        };
        Ok(Assign {
            name,
            append: a.append,
            index,
            value,
            array,
        })
    }

    fn redirects(&self, list: Option<&ast::RedirectList>) -> R<Vec<Redir>> {
        let mut out = Vec::new();
        for r in list.iter().flat_map(|l| l.0.iter()) {
            if let Some(r) = self.redirect(r)? {
                out.push(r);
            }
        }
        Ok(out)
    }

    /// One redirect; `None` for the `2>&1` brush adds for `|&`, which
    /// mvdan's tree does not have.
    fn redirect(&self, r: &ast::IoRedirect) -> R<Option<Redir>> {
        use ast::IoFileRedirectKind as K;
        let plain = |op: &'static str, target: Option<Word>| Redir {
            op,
            target,
            heredoc: None,
        };
        Ok(Some(match r {
            ast::IoRedirect::File(fd, kind, target) => {
                let op = match kind {
                    K::Read => "<",
                    K::Write => ">",
                    K::Append => ">>",
                    K::ReadAndWrite => "<>",
                    K::Clobber => ">|",
                    K::DuplicateInput => "<&",
                    K::DuplicateOutput => ">&",
                };
                let target = match target {
                    ast::IoFileRedirectTarget::Fd(1)
                        if *fd == Some(2) && matches!(kind, K::DuplicateOutput) =>
                    {
                        return Ok(None);
                    }
                    ast::IoFileRedirectTarget::Filename(w)
                    | ast::IoFileRedirectTarget::Duplicate(w) => self.word(&w.value)?,
                    ast::IoFileRedirectTarget::Fd(n) => vec![Part::Lit(n.to_string())],
                    ast::IoFileRedirectTarget::ProcessSubstitution(kind, s) => {
                        vec![self.process_substitution(kind, s)?]
                    }
                };
                plain(op, Some(target))
            }
            ast::IoRedirect::HereDocument(_, h) => {
                let body = if h.requires_expansion {
                    Heredoc::Expanded(self.heredoc_body(&h.doc.value)?)
                } else {
                    Heredoc::Literal
                };
                Redir {
                    op: if h.remove_tabs { "<<-" } else { "<<" },
                    target: Some(self.word(&h.here_end.value)?),
                    heredoc: Some(body),
                }
            }
            ast::IoRedirect::HereString(_, w) => {
                if self.posix() {
                    return Err(Refusal::Syntax("herestrings are a bash feature".into()));
                }
                plain("<<<", Some(self.word(&w.value)?))
            }
            ast::IoRedirect::OutputAndError(w, append) => {
                if self.posix() {
                    return Err(Refusal::Syntax("`&>` redirects are a bash feature".into()));
                }
                plain(
                    if *append { "&>>" } else { "&>" },
                    Some(self.word(&w.value)?),
                )
            }
        }))
    }

    fn heredoc_body(&self, body: &str) -> R<Word> {
        let pieces =
            bw::parse_heredoc(body, self.options()).map_err(|e| Refusal::Syntax(e.to_string()))?;
        self.pieces(&pieces, Quoting::Heredoc)
    }

    /// A word, which may be more than one: a lone `\r` outside quotes
    /// separates words, as mvdan's lexer reads it.
    fn words(&self, raw: &str) -> R<Vec<Word>> {
        let word = self.word(raw)?;
        if !word
            .iter()
            .any(|p| matches!(p, Part::Lit(s) if s.contains('\r')))
        {
            return Ok(vec![word]);
        }
        let mut words = Vec::new();
        let mut current: Word = Vec::new();
        for part in word {
            match part {
                Part::Lit(s) if s.contains('\r') => {
                    let mut pieces = s.split('\r').peekable();
                    while let Some(piece) = pieces.next() {
                        if !piece.is_empty() {
                            current.push(Part::Lit(piece.to_string()));
                        }
                        if pieces.peek().is_some() && !current.is_empty() {
                            words.push(std::mem::take(&mut current));
                        }
                    }
                }
                other => current.push(other),
            }
        }
        if !current.is_empty() {
            words.push(current);
        }
        Ok(words)
    }

    /// One raw word, parsed into its parts.
    pub(crate) fn word(&self, raw: &str) -> R<Word> {
        let pieces = bw::parse(raw, self.options()).map_err(|e| Refusal::Syntax(e.to_string()))?;
        self.pieces(&pieces, Quoting::None)
    }

    fn pieces(&self, pieces: &[WordPieceWithSource], quoting: Quoting) -> R<Word> {
        // A `${` brush left as text is one it could not parse, which
        // mvdan refuses too.
        let mut text_before = String::new();
        for p in pieces {
            match &p.piece {
                WordPiece::Text(t) => {
                    text_before.push_str(t);
                    if text_before.contains("${") {
                        return Err(Refusal::Syntax("invalid parameter expansion".into()));
                    }
                }
                _ => text_before.clear(),
            }
        }
        let mut out: Word = Vec::new();
        let push_lit = |out: &mut Word, text: &str| {
            if text.is_empty() {
                return;
            }
            if let Some(Part::Lit(last)) = out.last_mut() {
                last.push_str(text);
            } else {
                out.push(Part::Lit(text.to_string()));
            }
        };
        for p in pieces {
            match &p.piece {
                WordPiece::Text(t) => {
                    if quoting == Quoting::None {
                        self.unquoted_text(t, &mut out, &push_lit)?;
                    } else {
                        push_lit(&mut out, t);
                    }
                }
                // A line continuation is gone from mvdan's tree.
                WordPiece::EscapeSequence(s) if s == "\\\n" => {}
                WordPiece::EscapeSequence(s) => push_lit(&mut out, s),
                WordPiece::SingleQuotedText(t) => {
                    if quoting == Quoting::None {
                        out.push(Part::Sgl {
                            text: t.clone(),
                            dollar: false,
                        });
                    } else {
                        push_lit(&mut out, &format!("'{t}'"));
                    }
                }
                WordPiece::AnsiCQuotedText(t) => {
                    if self.posix() {
                        push_lit(&mut out, "$");
                        out.push(Part::Sgl {
                            text: t.clone(),
                            dollar: false,
                        });
                    } else {
                        out.push(Part::Sgl {
                            text: t.clone(),
                            dollar: true,
                        });
                    }
                }
                WordPiece::DoubleQuotedSequence(inner) => {
                    out.push(Part::Dbl(self.pieces(inner, Quoting::Double)?));
                }
                WordPiece::GettextDoubleQuotedSequence(inner) => {
                    if self.posix() {
                        push_lit(&mut out, "$");
                    }
                    out.push(Part::Dbl(self.pieces(inner, Quoting::Double)?));
                }
                WordPiece::TildeExpansion(_) => {
                    return Err(Refusal::Syntax("an unexpected tilde expansion".into()));
                }
                WordPiece::ParameterExpansion(pe) => {
                    out.push(Part::Param(Box::new(self.param(pe)?)))
                }
                WordPiece::CommandSubstitution(s) | WordPiece::BackquotedCommandSubstitution(s) => {
                    out.push(Part::CmdSubst(self.nested_program(s)?));
                }
                WordPiece::ArithmeticExpression(e) => out.push(Part::Arith(self.arith(&e.value)?)),
            }
        }
        Ok(out)
    }

    /// Unquoted text: literal, but for the extended globs in it (mvdan's
    /// ExtGlob parts, which bash and mksh have and POSIX refuses).
    fn unquoted_text(
        &self,
        text: &str,
        out: &mut Word,
        push_lit: &dyn Fn(&mut Word, &str),
    ) -> R<()> {
        let chars: Vec<char> = text.chars().collect();
        let mut lit = String::new();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            let opens = matches!(c, '?' | '*' | '+' | '@' | '!')
                && chars.get(i + 1) == Some(&'(')
                && chars.get(i + 2) != Some(&')');
            if !opens {
                lit.push(c);
                i += 1;
                continue;
            }
            // The pattern runs to the matching `)`.
            let mut depth = 1;
            let mut j = i + 2;
            while j < chars.len() && depth > 0 {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            if depth > 0 {
                return Err(Refusal::Syntax("an unclosed extended glob".into()));
            }
            if self.posix() {
                return Err(Refusal::Syntax("extended globs are a bash feature".into()));
            }
            push_lit(out, &lit);
            lit.clear();
            out.push(Part::ExtGlob(c, chars[i + 2..j - 1].iter().collect()));
            i = j;
        }
        push_lit(out, &lit);
        Ok(())
    }

    fn bash_only(&self, what: &str) -> R<()> {
        if self.posix() {
            return Err(Refusal::Syntax(format!("{what} is a bash feature")));
        }
        Ok(())
    }

    /// A parameter expansion: an operator with a word (`${x:-w}`), or one
    /// of the other forms.
    fn param(&self, pe: &ParameterExpr) -> R<ParamExp> {
        if let Some((parameter, indirect, op, word)) = exp_form(pe) {
            if matches!(
                op,
                ExpOp::UpperFirst | ExpOp::UpperAll | ExpOp::LowerFirst | ExpOp::LowerAll
            ) {
                self.bash_only("case expansions")?;
            }
            let mut out = self.parameter(parameter, indirect)?;
            let word = word.map_or(Ok(Vec::new()), |w| self.word(w))?;
            out.op = Some(ParamOp::Exp(op, word));
            return Ok(out);
        }
        Ok(match pe {
            ParameterExpr::Parameter {
                parameter,
                indirect,
            } => self.parameter(parameter, *indirect)?,
            ParameterExpr::ParameterLength {
                parameter,
                indirect,
            } => {
                let mut out = self.parameter(parameter, *indirect)?;
                out.length = true;
                out
            }
            ParameterExpr::Substring {
                parameter,
                indirect,
                offset,
                length,
            } => {
                self.bash_only("slicing")?;
                let mut out = self.parameter(parameter, *indirect)?;
                out.op = Some(ParamOp::Slice(
                    self.arith(&offset.value)?,
                    length.as_ref().map(|l| self.arith(&l.value)).transpose()?,
                ));
                out
            }
            ParameterExpr::Transform {
                parameter,
                indirect,
                op,
            } => {
                self.bash_only("this expansion operator")?;
                let mut out = self.parameter(parameter, *indirect)?;
                out.op = Some(ParamOp::Exp(ExpOp::Other(transform_letter(op)), Vec::new()));
                out
            }
            ParameterExpr::ReplaceSubstring {
                parameter,
                indirect,
                pattern,
                replacement,
                match_kind,
            } => {
                self.bash_only("search and replace")?;
                let mut out = self.parameter(parameter, *indirect)?;
                // mvdan reads no anchor: `${x/#a/b}` looks for `#a`.
                let mut orig = match match_kind {
                    SubstringMatchKind::Prefix => vec![Part::Lit("#".into())],
                    SubstringMatchKind::Suffix => vec![Part::Lit("%".into())],
                    _ => Vec::new(),
                };
                orig.extend(self.word(pattern)?);
                out.op = Some(ParamOp::Repl {
                    all: matches!(match_kind, SubstringMatchKind::Anywhere),
                    orig,
                    with: replacement.as_deref().map(|r| self.word(r)).transpose()?,
                });
                out
            }
            ParameterExpr::VariableNames { prefix, .. } => {
                self.bash_only("`${!foo*}`")?;
                ParamExp {
                    name: prefix.clone(),
                    index: None,
                    length: false,
                    excl: true,
                    op: Some(ParamOp::Unsupported),
                }
            }
            ParameterExpr::MemberKeys {
                variable_name,
                concatenate,
            } => {
                self.bash_only("`${!foo[@]}`")?;
                ParamExp {
                    name: variable_name.clone(),
                    index: Some(Index::All { star: *concatenate }),
                    length: false,
                    excl: true,
                    op: None,
                }
            }
            // The operator forms are exp_form's.
            _ => return Err(Refusal::Syntax("an unexpected parameter expansion".into())),
        })
    }

    fn parameter(&self, p: &Parameter, indirect: bool) -> R<ParamExp> {
        if indirect && self.posix() {
            return Err(Refusal::Syntax("`${!foo}` is a bash feature".into()));
        }
        let (name, index) = match p {
            Parameter::Positional(n) => (n.to_string(), None),
            Parameter::Special(s) => (
                match s {
                    SpecialParameter::AllPositionalParameters { concatenate: true } => "*",
                    SpecialParameter::AllPositionalParameters { concatenate: false } => "@",
                    SpecialParameter::PositionalParameterCount => "#",
                    SpecialParameter::LastExitStatus => "?",
                    SpecialParameter::CurrentOptionFlags => "-",
                    SpecialParameter::ProcessId => "$",
                    SpecialParameter::LastBackgroundProcessId => "!",
                    SpecialParameter::ShellName => "0",
                }
                .to_string(),
                None,
            ),
            Parameter::Named(n) => (n.clone(), None),
            Parameter::NamedWithIndex { name, index } => {
                if self.posix() {
                    return Err(Refusal::Syntax("arrays are a bash feature".into()));
                }
                let index = match index.as_str() {
                    "@" => Index::All { star: false },
                    "*" => Index::All { star: true },
                    other => Index::Expr(self.arith(other)?),
                };
                (name.clone(), Some(index))
            }
            Parameter::NamedWithAllIndices { name, concatenate } => {
                if self.posix() {
                    return Err(Refusal::Syntax("arrays are a bash feature".into()));
                }
                (name.clone(), Some(Index::All { star: *concatenate }))
            }
        };
        Ok(ParamExp {
            name,
            index,
            length: false,
            excl: indirect,
            op: None,
        })
    }

    /// An arithmetic expression's text: its operators, and its operands
    /// as words.
    pub(crate) fn arith(&self, text: &str) -> R<Arith> {
        let pieces = bw::parse(text, self.options()).map_err(|e| Refusal::Syntax(e.to_string()))?;
        let mut toks = Vec::new();
        let mut operand: Word = Vec::new();
        let flush = |operand: &mut Word, toks: &mut Vec<ArithTok>| {
            if !operand.is_empty() {
                toks.push(ArithTok::Operand(std::mem::take(operand)));
            }
        };
        let push_lit = |operand: &mut Word, c: char| {
            if let Some(Part::Lit(last)) = operand.last_mut() {
                last.push(c);
            } else {
                operand.push(Part::Lit(c.to_string()));
            }
        };
        for p in &pieces {
            let WordPiece::Text(t) = &p.piece else {
                let mut parts = self.pieces(std::slice::from_ref(p), Quoting::None)?;
                operand.append(&mut parts);
                continue;
            };
            let chars: Vec<char> = t.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let c = chars[i];
                if c.is_whitespace() {
                    flush(&mut operand, &mut toks);
                    i += 1;
                    continue;
                }
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '#' | '@' | '[' | ']' | '.') {
                    push_lit(&mut operand, c);
                    i += 1;
                    continue;
                }
                let rest: String = chars[i..].iter().take(3).collect();
                let Some(op) = crate::arith::OPERATORS
                    .iter()
                    .find(|op| rest.starts_with(**op))
                else {
                    return Err(Refusal::Syntax(format!(
                        "not a valid arithmetic operator: {c}"
                    )));
                };
                flush(&mut operand, &mut toks);
                toks.push(ArithTok::Op(op));
                i += op.chars().count();
            }
        }
        flush(&mut operand, &mut toks);
        let arith = Arith(toks);
        crate::arith::check(&arith).map_err(Refusal::Syntax)?;
        Ok(arith)
    }
}

/// A `${x<op>word}` form: its parameter, whether indirect, mvdan's
/// operator and the word; `None` for the other forms.
fn exp_form(pe: &ParameterExpr) -> Option<(&Parameter, bool, ExpOp, Option<&String>)> {
    let either = |t: &ParameterTestType, unset: ExpOp, or_null: ExpOp| match t {
        ParameterTestType::Unset => unset,
        ParameterTestType::UnsetOrNull => or_null,
    };
    use ExpOp as O;
    use ParameterExpr as P;
    Some(match pe {
        P::UseDefaultValues {
            parameter,
            indirect,
            test_type,
            default_value,
        } => (
            parameter,
            *indirect,
            either(test_type, O::DefaultUnset, O::DefaultUnsetOrNull),
            default_value.as_ref(),
        ),
        P::AssignDefaultValues {
            parameter,
            indirect,
            test_type,
            default_value,
        } => (
            parameter,
            *indirect,
            either(test_type, O::AssignUnset, O::AssignUnsetOrNull),
            default_value.as_ref(),
        ),
        P::IndicateErrorIfNullOrUnset {
            parameter,
            indirect,
            test_type,
            error_message,
        } => (
            parameter,
            *indirect,
            either(test_type, O::ErrorUnset, O::ErrorUnsetOrNull),
            error_message.as_ref(),
        ),
        P::UseAlternativeValue {
            parameter,
            indirect,
            test_type,
            alternative_value,
        } => (
            parameter,
            *indirect,
            either(test_type, O::AlternateUnset, O::AlternateUnsetOrNull),
            alternative_value.as_ref(),
        ),
        P::RemoveSmallestSuffixPattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::RemSmallSuffix, pattern.as_ref()),
        P::RemoveLargestSuffixPattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::RemLargeSuffix, pattern.as_ref()),
        P::RemoveSmallestPrefixPattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::RemSmallPrefix, pattern.as_ref()),
        P::RemoveLargestPrefixPattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::RemLargePrefix, pattern.as_ref()),
        P::UppercaseFirstChar {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::UpperFirst, pattern.as_ref()),
        P::UppercasePattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::UpperAll, pattern.as_ref()),
        P::LowercaseFirstChar {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::LowerFirst, pattern.as_ref()),
        P::LowercasePattern {
            parameter,
            indirect,
            pattern,
        } => (parameter, *indirect, O::LowerAll, pattern.as_ref()),
        _ => return None,
    })
}

/// The letter mvdan's `${x@<letter>}` names a transform by.
fn transform_letter(op: &ParameterTransformOp) -> char {
    match op {
        ParameterTransformOp::CapitalizeInitial => 'u',
        ParameterTransformOp::ExpandEscapeSequences => 'E',
        ParameterTransformOp::PossiblyQuoteWithArraysExpanded {
            separate_words: true,
        } => 'k',
        ParameterTransformOp::PossiblyQuoteWithArraysExpanded {
            separate_words: false,
        } => 'K',
        ParameterTransformOp::PromptExpand => 'P',
        ParameterTransformOp::Quoted => 'Q',
        ParameterTransformOp::ToAssignmentLogic => 'A',
        ParameterTransformOp::ToAttributeFlags => 'a',
        ParameterTransformOp::ToLowerCase => 'L',
        ParameterTransformOp::ToUpperCase => 'U',
    }
}

/// The quoting a word's pieces are in.
#[derive(Copy, Clone, PartialEq, Eq)]
enum Quoting {
    None,
    Double,
    Heredoc,
}

fn stmt(cmd: Cmd) -> Stmt {
    Stmt {
        cmd,
        redirs: Vec::new(),
        background: false,
    }
}
