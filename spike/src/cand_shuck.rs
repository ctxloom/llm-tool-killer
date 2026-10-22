//! shuck-parser =0.2.3 (+ shuck-ast =0.2.3) -> neutral AST.
//!
//! shuck's AST is close to mvdan's: Stmt carries redirects/terminator, binary
//! commands are a tree, substitutions are parsed in place. Literal text is a
//! span into the source, so the converter carries `src`.

use crate::cand_brush::{walk_stmts, walk_word_substs};
use crate::neutral::*;
use shuck_ast as a;
use shuck_parser::parser::{ParseStatus, Parser};

pub fn convert_src(src: &str) -> Result<Vec<NStmt>, String> {
    let r = Parser::new(src).parse();
    match r.status {
        ParseStatus::Clean => {}
        s => {
            return Err(format!(
                "{s:?}: {}",
                r.diagnostics.first().map(|d| d.message.clone()).or(r.terminal_error.map(|e| e.to_string())).unwrap_or_default()
            ));
        }
    }
    let cx = Cx { src };
    Ok(cx.seq(&r.file.body))
}

struct Cx<'s> {
    src: &'s str,
}

impl<'s> Cx<'s> {
    fn seq(&self, s: &a::StmtSeq) -> Vec<NStmt> {
        s.stmts.iter().map(|st| self.stmt(st)).collect()
    }

    fn stmt(&self, st: &a::Stmt) -> NStmt {
        let background = matches!(st.terminator, Some(a::StmtTerminator::Background(_)));
        let redirs: Vec<NRedir> = st.redirects.iter().map(|r| self.redir(r)).collect();
        let cmd = match &st.command {
            a::Command::Simple(sc) if self.word(&sc.name).first().is_some_and(|p| matches!(p, WPart::Lit(t) if t == "let")) => {
                let mut calls = vec![];
                self.walk_words(&sc.args, &mut calls);
                NCmd::Compound(calls)
            }
            a::Command::Simple(sc) => {
                let call = self.call(&sc.assignments, std::iter::once(&sc.name).chain(sc.args.iter()));
                if call.args.is_empty() && call.assigns.is_empty() { NCmd::None } else { NCmd::Call(call) }
            }
            a::Command::Builtin(b) => {
                // mvdan has no separate builtin node: break/continue/return/exit are CallExprs.
                let (kw, first, extra, assigns) = match b {
                    a::BuiltinCommand::Break(c) => ("break", &c.depth, &c.extra_args, &c.assignments),
                    a::BuiltinCommand::Continue(c) => ("continue", &c.depth, &c.extra_args, &c.assignments),
                    a::BuiltinCommand::Return(c) => ("return", &c.code, &c.extra_args, &c.assignments),
                    a::BuiltinCommand::Exit(c) => ("exit", &c.code, &c.extra_args, &c.assignments),
                };
                let kw = a::Word::literal(kw);
                NCmd::Call(self.call(assigns, std::iter::once(&kw).chain(first.iter()).chain(extra.iter())))
            }
            a::Command::Binary(b) => {
                let op = match b.op {
                    a::BinaryOp::And => BinOp::And,
                    a::BinaryOp::Or => BinOp::Or,
                    a::BinaryOp::Pipe | a::BinaryOp::PipeAll => BinOp::Pipe,
                };
                NCmd::Binary(op, Box::new(self.stmt(&b.left)), Box::new(self.stmt(&b.right)))
            }
            a::Command::Compound(a::CompoundCommand::BraceGroup(s)) => NCmd::Block(self.seq(s)),
            a::Command::Compound(a::CompoundCommand::Subshell(s)) => NCmd::Subshell(self.seq(s)),
            other => {
                let mut calls = vec![];
                self.walk_command(other, &mut calls);
                NCmd::Compound(calls)
            }
        };
        NStmt { cmd, redirs, background }
    }

    fn call<'w>(&self, assigns: &[a::Assignment], words: impl Iterator<Item = &'w a::Word>) -> NCall {
        NCall {
            assigns: assigns.iter().map(|x| self.assign(x)).collect(),
            args: words.map(|w| self.word(w)).filter(|w| !w.iter().all(|p| matches!(p, WPart::Lit(t) if t.is_empty()))).collect(),
        }
    }

    fn assign(&self, x: &a::Assignment) -> (String, Option<NWord>) {
        let v = match &x.value {
            a::AssignmentValue::Scalar(w) => Some(self.word(w)),
            a::AssignmentValue::Compound(_) => None,
        };
        (x.target.name.as_str().to_string(), v)
    }

    fn redir(&self, r: &a::Redirect) -> NRedir {
        use a::RedirectKind as K;
        let op = match r.kind {
            K::Output => ">",
            K::Clobber => ">|",
            K::Append => ">>",
            K::Input => "<",
            K::ReadWrite => "<>",
            K::HereDoc => "<<",
            K::HereDocStrip => "<<-",
            K::HereString => "<<<",
            K::DupOutput => ">&",
            K::DupInput => "<&",
            K::OutputBoth => "&>",
        };
        let target = match &r.target {
            a::RedirectTarget::Word(w) => Some(self.word(w)),
            a::RedirectTarget::Heredoc(h) => Some(self.word(&h.delimiter.raw)),
        };
        NRedir { op: op.into(), target }
    }

    fn word(&self, w: &a::Word) -> NWord {
        let mut v: NWord = w.parts.iter().enumerate().map(|(i, p)| self.part(&p.kind, p.span, false, i == 0)).collect();
        // shuck has no tilde node: recognise a leading unquoted `~user/` here.
        if let (Some(WPart::Lit(t)), Some(a::WordPart::Literal(_))) = (v.first(), w.parts.first().map(|p| &p.kind)) {
            if let Some(rest) = t.strip_prefix('~') {
                let (user, tail) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
                if user.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) {
                    let user = (!user.is_empty()).then(|| user.to_string());
                    let tail = tail.to_string();
                    v.splice(0..1, [WPart::Tilde(user), WPart::Lit(tail)]);
                }
            }
        }
        v
    }

    fn lit_text(&self, t: &a::LiteralText, span: a::Span) -> (String, bool) {
        match t {
            a::LiteralText::Source => (span.slice(self.src).to_string(), true),
            other => (other.as_str(self.src, span).to_string(), false),
        }
    }

    fn part(&self, p: &a::WordPart, span: a::Span, in_dq: bool, first: bool) -> WPart {
        match p {
            a::WordPart::Literal(t) => {
                let (s, raw) = self.lit_text(t, span);
                if !raw {
                    return WPart::Lit(s);
                }
                if in_dq {
                    WPart::Lit(unescape_dquoted(&s))
                } else if first && s.starts_with('~') && false {
                    WPart::Lit(s)
                } else {
                    WPart::Lit(unescape_unquoted(&s))
                }
            }
            a::WordPart::SingleQuoted { value, dollar } => {
                let s = value.slice(self.src).to_string();
                if *dollar && value.is_source_backed() { WPart::Quoted(decode_ansi_c(&s)) } else { WPart::Quoted(s) }
            }
            a::WordPart::DoubleQuoted { parts, .. } => {
                WPart::Dbl(parts.iter().map(|q| self.part(&q.kind, q.span, true, false)).collect())
            }
            a::WordPart::Variable(n) => WPart::Param(Param { name: n.as_str().into(), op: ParamOp::Plain, colon: false, arg: None }),
            a::WordPart::CommandSubstitution { body, .. } => WPart::Subst(self.seq(body)),
            a::WordPart::ProcessSubstitution { body, .. } => WPart::ProcSubst(self.seq(body)),
            a::WordPart::ArithmeticExpansion { expression, .. } => WPart::Arith(expression.slice(self.src).to_string()),
            a::WordPart::Parameter(pe) => self.param_exp(pe),
            a::WordPart::ParameterExpansion { reference, operator, operand_word_ast, colon_variant, .. } => {
                self.param_op(reference, operator, operand_word_ast.as_deref(), *colon_variant)
            }
            a::WordPart::Length(r) => WPart::Param(Param { name: r.name.as_str().into(), op: ParamOp::Len, colon: false, arg: None }),
            a::WordPart::ArrayAccess(r) => WPart::Param(Param { name: r.name.as_str().into(), op: ParamOp::Plain, colon: false, arg: None }),
            a::WordPart::Substring { reference, offset, length, .. } => WPart::Param(Param {
                name: reference.name.as_str().into(),
                op: ParamOp::Substr { offset: offset.slice(self.src).into(), len: length.as_ref().map(|l| l.slice(self.src).into()) },
                colon: false,
                arg: None,
            }),
            other => WPart::Unsupported(format!("{:?}", std::mem::discriminant(other))),
        }
    }

    fn param_exp(&self, pe: &a::ParameterExpansion) -> WPart {
        use a::BourneParameterExpansion as B;
        match &pe.syntax {
            a::ParameterExpansionSyntax::Bourne(b) => match b {
                B::Access { reference } => WPart::Param(Param { name: reference.name.as_str().into(), op: ParamOp::Plain, colon: false, arg: None }),
                B::Length { reference } => WPart::Param(Param { name: reference.name.as_str().into(), op: ParamOp::Len, colon: false, arg: None }),
                B::Operation { reference, operator, operand_word_ast, colon_variant, .. } => {
                    self.param_op(reference, operator, operand_word_ast.as_deref(), *colon_variant)
                }
                B::Slice { reference, offset, length, .. } => WPart::Param(Param {
                    name: reference.name.as_str().into(),
                    op: ParamOp::Substr { offset: offset.slice(self.src).into(), len: length.as_ref().map(|l| l.slice(self.src).into()) },
                    colon: false,
                    arg: None,
                }),
                other => WPart::Unsupported(format!("{:?}", std::mem::discriminant(other))),
            },
            a::ParameterExpansionSyntax::Zsh(_) => WPart::Unsupported("zsh".into()),
        }
    }

    fn pattern_word(&self, p: &a::Pattern) -> NWord {
        vec![WPart::Lit(p.span.slice(self.src).to_string())]
    }

    fn param_op(&self, r: &a::VarRef, op: &a::ParameterOp, operand: Option<&a::Word>, colon: bool) -> WPart {
        use a::ParameterOp as O;
        let name = r.name.as_str().to_string();
        let arg = operand.map(|w| self.word(w));
        let (op, arg) = match op {
            O::UseDefault => (ParamOp::Default, arg),
            O::AssignDefault => (ParamOp::Assign, arg),
            O::UseReplacement => (ParamOp::Alt, arg),
            O::Error => (ParamOp::Error, arg),
            O::RemovePrefixShort { pattern } => (ParamOp::TrimPrefix { longest: false }, Some(self.pattern_word(pattern))),
            O::RemovePrefixLong { pattern } => (ParamOp::TrimPrefix { longest: true }, Some(self.pattern_word(pattern))),
            O::RemoveSuffixShort { pattern } => (ParamOp::TrimSuffix { longest: false }, Some(self.pattern_word(pattern))),
            O::RemoveSuffixLong { pattern } => (ParamOp::TrimSuffix { longest: true }, Some(self.pattern_word(pattern))),
            O::ReplaceFirst { pattern, replacement_word_ast, .. } => {
                (ParamOp::Replace { all: false, repl: Some(self.word(replacement_word_ast)) }, Some(self.pattern_word(pattern)))
            }
            O::ReplaceAll { pattern, replacement_word_ast, .. } => {
                (ParamOp::Replace { all: true, repl: Some(self.word(replacement_word_ast)) }, Some(self.pattern_word(pattern)))
            }
            _ => (ParamOp::Other, None),
        };
        WPart::Param(Param { name, op, colon, arg })
    }

    // ---- syntax.Walk stand-in.

    fn walk_seq(&self, s: &a::StmtSeq, out: &mut Vec<NCall>) {
        walk_stmts(&self.seq(s), out);
    }

    fn walk_words(&self, ws: &[a::Word], out: &mut Vec<NCall>) {
        for w in ws {
            walk_word_substs(&self.word(w), out);
        }
    }

    fn walk_cond(&self, e: &a::ConditionalExpr, out: &mut Vec<NCall>) {
        match e {
            a::ConditionalExpr::Binary(b) => {
                self.walk_cond(&b.left, out);
                self.walk_cond(&b.right, out);
            }
            a::ConditionalExpr::Unary(u) => self.walk_cond(&u.expr, out),
            a::ConditionalExpr::Parenthesized(p) => self.walk_cond(&p.expr, out),
            a::ConditionalExpr::Word(w) | a::ConditionalExpr::Regex(w) => self.walk_words(std::slice::from_ref(w), out),
            _ => {}
        }
    }

    fn walk_command(&self, c: &a::Command, out: &mut Vec<NCall>) {
        use a::CompoundCommand as C;
        match c {
            a::Command::Decl(d) => {
                for op in &d.operands {
                    match op {
                        a::DeclOperand::Flag(w) | a::DeclOperand::Dynamic(w) => self.walk_words(std::slice::from_ref(w), out),
                        a::DeclOperand::Assignment(x) => {
                            if let (_, Some(w)) = self.assign(x) {
                                walk_word_substs(&w, out)
                            }
                        }
                        a::DeclOperand::Name(_) => {}
                    }
                }
            }
            a::Command::Function(f) => walk_stmts(&[self.stmt(&f.body)], out),
            a::Command::AnonymousFunction(f) => walk_stmts(&[self.stmt(&f.body)], out),
            a::Command::Compound(cc) => match cc {
                C::If(i) => {
                    self.walk_seq(&i.condition, out);
                    self.walk_seq(&i.then_branch, out);
                    for (c, b) in &i.elif_branches {
                        self.walk_seq(c, out);
                        self.walk_seq(b, out);
                    }
                    if let Some(e) = &i.else_branch {
                        self.walk_seq(e, out);
                    }
                }
                C::For(f) => {
                    if let Some(ws) = &f.words {
                        self.walk_words(ws, out);
                    }
                    self.walk_seq(&f.body, out);
                }
                C::Repeat(r) => self.walk_seq(&r.body, out),
                C::Foreach(f) => {
                    self.walk_words(&f.words, out);
                    self.walk_seq(&f.body, out);
                }
                C::ArithmeticFor(f) => self.walk_seq(&f.body, out),
                C::While(w) => {
                    self.walk_seq(&w.condition, out);
                    self.walk_seq(&w.body, out);
                }
                C::Until(w) => {
                    self.walk_seq(&w.condition, out);
                    self.walk_seq(&w.body, out);
                }
                C::Case(c) => {
                    self.walk_words(std::slice::from_ref(&c.word), out);
                    for it in &c.cases {
                        self.walk_seq(&it.body, out);
                    }
                }
                C::Select(s) => {
                    self.walk_words(&s.words, out);
                    self.walk_seq(&s.body, out);
                }
                C::Subshell(s) | C::BraceGroup(s) => self.walk_seq(s, out),
                C::Arithmetic(_) => {}
                C::Time(t) => {
                    if let Some(s) = &t.command {
                        walk_stmts(&[self.stmt(s)], out)
                    }
                }
                C::Conditional(c) => self.walk_cond(&c.expression, out),
                C::Coproc(c) => walk_stmts(&[self.stmt(&c.body)], out),
                C::Always(x) => {
                    self.walk_seq(&x.body, out);
                    self.walk_seq(&x.always_body, out);
                }
            },
            other => walk_stmts(
                &[NStmt { cmd: self.stmt(&a::Stmt { command: other.clone(), ..dummy_stmt() }).cmd, redirs: vec![], background: false }],
                out,
            ),
        }
    }
}

fn dummy_stmt() -> a::Stmt {
    a::Stmt {
        leading_comments: vec![],
        command: a::Command::Simple(a::SimpleCommand {
            name: a::Word::literal(""),
            args: vec![],
            assignments: Box::new([]),
            span: a::Span::new(),
        }),
        negated: false,
        redirects: Box::new([]),
        terminator: None,
        terminator_span: None,
        inline_comment: None,
        span: a::Span::new(),
    }
}
