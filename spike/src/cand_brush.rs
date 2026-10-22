//! brush-parser =0.4.0 -> neutral AST.
//!
//! brush keeps words as raw strings at the program level; a second parse
//! (`brush_parser::word::parse`) yields pieces, and a command substitution's
//! body is again a raw string that must be re-parsed as a program. So the
//! converter is recursive over three parsers (program, word, program).

use crate::neutral::*;
use brush_parser::ast;
use brush_parser::word::{self as bw, Parameter, ParameterExpr, ParameterTestType, WordPiece};

pub struct Ctx {
    pub opts: brush_parser::ParserOptions,
}

pub fn parse(src: &str) -> Result<ast::Program, String> {
    let opts = brush_parser::ParserOptions::default();
    let mut p = brush_parser::Parser::new(std::io::BufReader::new(src.as_bytes()), &opts);
    p.parse_program().map_err(|e| format!("{e}"))
}

pub fn convert_src(src: &str) -> Result<Vec<NStmt>, String> {
    let prog = parse(src)?;
    let cx = Ctx { opts: brush_parser::ParserOptions::default() };
    cx.program(&prog)
}

type R<T> = Result<T, String>;

impl Ctx {
    pub fn program(&self, p: &ast::Program) -> R<Vec<NStmt>> {
        let mut out = vec![];
        for cc in &p.complete_commands {
            out.extend(self.list(cc)?);
        }
        Ok(out)
    }

    fn list(&self, l: &ast::CompoundList) -> R<Vec<NStmt>> {
        l.0.iter()
            .map(|ast::CompoundListItem(ao, sep)| {
                let mut st = self.and_or(ao)?;
                st.background = matches!(sep, ast::SeparatorOperator::Async);
                Ok(st)
            })
            .collect()
    }

    fn and_or(&self, ao: &ast::AndOrList) -> R<NStmt> {
        let mut acc = self.pipeline(&ao.first)?;
        for a in &ao.additional {
            let (op, p) = match a {
                ast::AndOr::And(p) => (BinOp::And, p),
                ast::AndOr::Or(p) => (BinOp::Or, p),
            };
            acc = NStmt { cmd: NCmd::Binary(op, Box::new(acc), Box::new(self.pipeline(p)?)), redirs: vec![], background: false };
        }
        Ok(acc)
    }

    fn pipeline(&self, p: &ast::Pipeline) -> R<NStmt> {
        if p.timed.is_some() {
            // mvdan: TimeClause -> lowerCompound (Walk for calls).
            let mut calls = vec![];
            for c in &p.seq {
                self.walk_command(c, &mut calls)?;
            }
            return Ok(NStmt { cmd: NCmd::Compound(calls), redirs: vec![], background: false });
        }
        let mut stmts: Vec<NStmt> = p.seq.iter().map(|c| self.command(c)).collect::<R<_>>()?;
        if stmts.is_empty() {
            return Ok(NStmt { cmd: NCmd::None, redirs: vec![], background: false });
        }
        let mut acc = stmts.remove(0);
        for s in stmts {
            acc = NStmt { cmd: NCmd::Binary(BinOp::Pipe, Box::new(acc), Box::new(s)), redirs: vec![], background: false };
        }
        Ok(acc)
    }

    fn command(&self, c: &ast::Command) -> R<NStmt> {
        Ok(match c {
            ast::Command::Simple(sc) => self.simple(sc)?,
            ast::Command::Compound(cc, redirs) => {
                let redirs = self.redirs(redirs.as_ref())?;
                let cmd = match cc {
                    ast::CompoundCommand::BraceGroup(b) => NCmd::Block(self.list(&b.list)?),
                    ast::CompoundCommand::Subshell(s) => NCmd::Subshell(self.list(&s.list)?),
                    _ => {
                        let mut calls = vec![];
                        self.walk_compound(cc, &mut calls)?;
                        NCmd::Compound(calls)
                    }
                };
                NStmt { cmd, redirs, background: false }
            }
            ast::Command::Function(_) | ast::Command::ExtendedTest(..) => {
                let mut calls = vec![];
                self.walk_command(c, &mut calls)?;
                NStmt { cmd: NCmd::Compound(calls), redirs: vec![], background: false }
            }
        })
    }

    fn items<'a>(sc: &'a ast::SimpleCommand) -> Vec<&'a ast::CommandPrefixOrSuffixItem> {
        let mut v: Vec<&ast::CommandPrefixOrSuffixItem> = vec![];
        if let Some(p) = &sc.prefix {
            v.extend(p.0.iter());
        }
        v
    }

    fn simple(&self, sc: &ast::SimpleCommand) -> R<NStmt> {
        let name = sc.word_or_name.as_ref().map(|w| w.value.as_str());
        if name.is_some_and(|n| is_decl_builtin(n) || n == "let") {
            // mvdan: DeclClause / LetClause -> lowerCompound: the command itself
            // vanishes, only substitutions inside it surface.
            let mut calls = vec![];
            self.walk_simple_for_substs(sc, &mut calls)?;
            return Ok(NStmt { cmd: NCmd::Compound(calls), redirs: vec![], background: false });
        }
        let mut call = NCall::default();
        let mut redirs = vec![];
        for it in Self::items(sc) {
            match it {
                ast::CommandPrefixOrSuffixItem::AssignmentWord(a, _) => call.assigns.push(self.assign(a)?),
                ast::CommandPrefixOrSuffixItem::IoRedirect(r) => redirs.push(self.redir(r)?),
                ast::CommandPrefixOrSuffixItem::Word(w) => call.args.push(self.word(&w.value)?),
                ast::CommandPrefixOrSuffixItem::ProcessSubstitution(_, s) => call.args.push(vec![WPart::ProcSubst(self.list(&s.list)?)]),
            }
        }
        if let Some(w) = &sc.word_or_name {
            call.args.push(self.word(&w.value)?);
        }
        if let Some(s) = &sc.suffix {
            for it in &s.0 {
                match it {
                    ast::CommandPrefixOrSuffixItem::IoRedirect(r) => redirs.push(self.redir(r)?),
                    ast::CommandPrefixOrSuffixItem::Word(w) => call.args.push(self.word(&w.value)?),
                    ast::CommandPrefixOrSuffixItem::AssignmentWord(_, w) => call.args.push(self.word(&w.value)?),
                    ast::CommandPrefixOrSuffixItem::ProcessSubstitution(_, s) => call.args.push(vec![WPart::ProcSubst(self.list(&s.list)?)]),
                }
            }
        }
        let cmd = if call.args.is_empty() && call.assigns.is_empty() { NCmd::None } else { NCmd::Call(call) };
        Ok(NStmt { cmd, redirs, background: false })
    }

    fn assign(&self, a: &ast::Assignment) -> R<(String, Option<NWord>)> {
        let name = match &a.name {
            ast::AssignmentName::VariableName(n) => n.clone(),
            ast::AssignmentName::ArrayElementName(n, _) => n.clone(),
        };
        let val = match &a.value {
            ast::AssignmentValue::Scalar(w) => Some(self.word(&w.value)?),
            ast::AssignmentValue::Array(_) => None, // mvdan: Assign.Value nil for arrays
        };
        Ok((name, val))
    }

    fn redirs(&self, r: Option<&ast::RedirectList>) -> R<Vec<NRedir>> {
        match r {
            None => Ok(vec![]),
            Some(l) => l.0.iter().map(|r| self.redir(r)).collect(),
        }
    }

    fn redir(&self, r: &ast::IoRedirect) -> R<NRedir> {
        use ast::IoFileRedirectKind as K;
        Ok(match r {
            ast::IoRedirect::File(_fd, kind, target) => {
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
                    ast::IoFileRedirectTarget::Filename(w) | ast::IoFileRedirectTarget::Duplicate(w) => Some(self.word(&w.value)?),
                    ast::IoFileRedirectTarget::Fd(n) => Some(vec![WPart::Lit(n.to_string())]),
                    ast::IoFileRedirectTarget::ProcessSubstitution(_, s) => Some(vec![WPart::ProcSubst(self.list(&s.list)?)]),
                };
                NRedir { op: op.into(), target }
            }
            ast::IoRedirect::HereDocument(_, h) => NRedir {
                op: if h.remove_tabs { "<<-".into() } else { "<<".into() },
                target: Some(self.word(&h.here_end.value)?),
            },
            ast::IoRedirect::HereString(_, w) => NRedir { op: "<<<".into(), target: Some(self.word(&w.value)?) },
            ast::IoRedirect::OutputAndError(w, append) => NRedir {
                op: if *append { "&>>".into() } else { "&>".into() },
                target: Some(self.word(&w.value)?),
            },
        })
    }

    pub fn word(&self, raw: &str) -> R<NWord> {
        let pieces = bw::parse(raw, &self.opts).map_err(|e| format!("word {raw:?}: {e}"))?;
        let mut out = vec![];
        for (i, p) in pieces.iter().enumerate() {
            out.push(self.piece(&p.piece, i == 0, false)?);
        }
        Ok(out)
    }

    fn piece(&self, p: &WordPiece, first: bool, in_dq: bool) -> R<WPart> {
        Ok(match p {
            WordPiece::Text(t) => {
                if in_dq {
                    WPart::Lit(t.clone())
                } else if first && t.starts_with('~') {
                    // brush leaves a mid-word or unexpandable tilde as text.
                    WPart::Lit(t.clone())
                } else {
                    WPart::Lit(t.clone())
                }
            }
            WordPiece::SingleQuotedText(t) => WPart::Quoted(t.clone()),
            WordPiece::AnsiCQuotedText(t) => WPart::Quoted(decode_ansi_c(t)),
            WordPiece::DoubleQuotedSequence(v) | WordPiece::GettextDoubleQuotedSequence(v) => {
                WPart::Dbl(v.iter().map(|p| self.piece(&p.piece, false, true)).collect::<R<_>>()?)
            }
            WordPiece::TildeExpansion(t) => match t {
                bw::TildeExpr::Home => WPart::Tilde(None),
                bw::TildeExpr::UserHome(u) => WPart::Tilde(Some(u.clone())),
                _ => WPart::Unsupported("tilde".into()),
            },
            WordPiece::ParameterExpansion(pe) => self.param(pe)?,
            WordPiece::CommandSubstitution(s) | WordPiece::BackquotedCommandSubstitution(s) => WPart::Subst(convert_src(s)?),
            WordPiece::EscapeSequence(s) => {
                if in_dq {
                    WPart::Lit(unescape_dquoted(s))
                } else {
                    WPart::Lit(unescape_unquoted(s))
                }
            }
            WordPiece::ArithmeticExpression(e) => WPart::Arith(e.value.clone()),
        })
    }

    fn pname(p: &Parameter) -> String {
        match p {
            Parameter::Positional(n) => n.to_string(),
            Parameter::Special(s) => format!("{s:?}"),
            Parameter::Named(n) => n.clone(),
            Parameter::NamedWithIndex { name, .. } => name.clone(),
            Parameter::NamedWithAllIndices { name, .. } => name.clone(),
        }
    }

    fn opt_word(&self, s: &Option<String>) -> R<Option<NWord>> {
        s.as_ref().map(|s| self.word(s)).transpose()
    }

    fn param(&self, pe: &ParameterExpr) -> R<WPart> {
        let mk = |parameter: &Parameter, op: ParamOp, colon: bool, arg: Option<NWord>| {
            WPart::Param(Param { name: Self::pname(parameter), op, colon, arg })
        };
        let colon = |t: &ParameterTestType| matches!(t, ParameterTestType::UnsetOrNull);
        Ok(match pe {
            ParameterExpr::Parameter { parameter, indirect: false } => mk(parameter, ParamOp::Plain, false, None),
            ParameterExpr::UseDefaultValues { parameter, indirect: false, test_type, default_value } => {
                mk(parameter, ParamOp::Default, colon(test_type), self.opt_word(default_value)?)
            }
            ParameterExpr::AssignDefaultValues { parameter, indirect: false, test_type, default_value } => {
                mk(parameter, ParamOp::Assign, colon(test_type), self.opt_word(default_value)?)
            }
            ParameterExpr::UseAlternativeValue { parameter, indirect: false, test_type, alternative_value } => {
                mk(parameter, ParamOp::Alt, colon(test_type), self.opt_word(alternative_value)?)
            }
            ParameterExpr::IndicateErrorIfNullOrUnset { parameter, indirect: false, test_type, .. } => {
                mk(parameter, ParamOp::Error, colon(test_type), None)
            }
            ParameterExpr::ParameterLength { parameter, indirect: false } => mk(parameter, ParamOp::Len, false, None),
            ParameterExpr::RemoveSmallestSuffixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimSuffix { longest: false }, false, self.opt_word(pattern)?)
            }
            ParameterExpr::RemoveLargestSuffixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimSuffix { longest: true }, false, self.opt_word(pattern)?)
            }
            ParameterExpr::RemoveSmallestPrefixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimPrefix { longest: false }, false, self.opt_word(pattern)?)
            }
            ParameterExpr::RemoveLargestPrefixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimPrefix { longest: true }, false, self.opt_word(pattern)?)
            }
            ParameterExpr::Substring { parameter, indirect: false, offset, length } => mk(
                parameter,
                ParamOp::Substr { offset: offset.value.clone(), len: length.as_ref().map(|l| l.value.clone()) },
                false,
                None,
            ),
            ParameterExpr::ReplaceSubstring { parameter, indirect: false, pattern, replacement, match_kind } => {
                let all = matches!(match_kind, bw::SubstringMatchKind::Anywhere);
                if matches!(match_kind, bw::SubstringMatchKind::Prefix | bw::SubstringMatchKind::Suffix) {
                    WPart::Unsupported("replace-anchored".into())
                } else {
                    mk(parameter, ParamOp::Replace { all, repl: self.opt_word(replacement)? }, false, Some(self.word(pattern)?))
                }
            }
            other => WPart::Unsupported(format!("{other:?}")),
        })
    }

    // ---- syntax.Walk stand-in: collect CallExprs in pre-order, stop at each.

    fn walk_list(&self, l: &ast::CompoundList, out: &mut Vec<NCall>) -> R<()> {
        for ast::CompoundListItem(ao, _) in &l.0 {
            for (_, p) in ao.iter() {
                for c in &p.seq {
                    self.walk_command(c, out)?;
                }
            }
        }
        Ok(())
    }

    fn walk_command(&self, c: &ast::Command, out: &mut Vec<NCall>) -> R<()> {
        match c {
            ast::Command::Simple(sc) => {
                let name = sc.word_or_name.as_ref().map(|w| w.value.as_str());
                if name.is_some_and(|n| is_decl_builtin(n) || n == "let") {
                    return self.walk_simple_for_substs(sc, out);
                }
                let st = self.simple(sc)?;
                if let NCmd::Call(call) = st.cmd {
                    out.push(call);
                }
                // Walk continues into the Stmt's redirects.
                for r in &st.redirs {
                    if let Some(t) = &r.target {
                        walk_word_substs(t, out);
                    }
                }
            }
            ast::Command::Compound(cc, redirs) => {
                self.walk_compound(cc, out)?;
                for r in self.redirs(redirs.as_ref())? {
                    if let Some(t) = &r.target {
                        walk_word_substs(&t, out);
                    }
                }
            }
            ast::Command::Function(f) => {
                self.walk_compound(&f.body.0, out)?;
            }
            ast::Command::ExtendedTest(e, _) => self.walk_ext_test(&e.expr, out)?,
        }
        Ok(())
    }

    fn walk_simple_for_substs(&self, sc: &ast::SimpleCommand, out: &mut Vec<NCall>) -> R<()> {
        let mut words: Vec<&str> = vec![];
        for it in Self::items(sc).into_iter().chain(sc.suffix.iter().flat_map(|s| s.0.iter())) {
            match it {
                ast::CommandPrefixOrSuffixItem::Word(w) | ast::CommandPrefixOrSuffixItem::AssignmentWord(_, w) => words.push(&w.value),
                _ => {}
            }
        }
        for w in words {
            let w = self.word(w)?;
            walk_word_substs(&w, out);
        }
        Ok(())
    }

    fn walk_ext_test(&self, e: &ast::ExtendedTestExpr, out: &mut Vec<NCall>) -> R<()> {
        use ast::ExtendedTestExpr as E;
        match e {
            E::And(a, b) | E::Or(a, b) => {
                self.walk_ext_test(a, out)?;
                self.walk_ext_test(b, out)?;
            }
            E::Not(a) | E::Parenthesized(a) => self.walk_ext_test(a, out)?,
            E::UnaryTest(_, w) => walk_word_substs(&self.word(&w.value)?, out),
            E::BinaryTest(_, a, b) => {
                walk_word_substs(&self.word(&a.value)?, out);
                walk_word_substs(&self.word(&b.value)?, out);
            }
        }
        Ok(())
    }

    fn walk_compound(&self, cc: &ast::CompoundCommand, out: &mut Vec<NCall>) -> R<()> {
        use ast::CompoundCommand as C;
        match cc {
            C::Arithmetic(_) | C::ArithmeticForClause(_) if false => {}
            C::Arithmetic(_) => {}
            C::ArithmeticForClause(f) => self.walk_list(&f.body.list, out)?,
            C::BraceGroup(b) => self.walk_list(&b.list, out)?,
            C::Subshell(s) => self.walk_list(&s.list, out)?,
            C::ForClause(f) => {
                for w in f.values.iter().flatten() {
                    walk_word_substs(&self.word(&w.value)?, out);
                }
                self.walk_list(&f.body.list, out)?;
            }
            C::CaseClause(c) => {
                walk_word_substs(&self.word(&c.value.value)?, out);
                for it in &c.cases {
                    for p in &it.patterns {
                        walk_word_substs(&self.word(&p.value)?, out);
                    }
                    if let Some(l) = &it.cmd {
                        self.walk_list(l, out)?;
                    }
                }
            }
            C::IfClause(i) => {
                self.walk_list(&i.condition, out)?;
                self.walk_list(&i.then, out)?;
                for e in i.elses.iter().flatten() {
                    if let Some(c) = &e.condition {
                        self.walk_list(c, out)?;
                    }
                    self.walk_list(&e.body, out)?;
                }
            }
            C::WhileClause(w) | C::UntilClause(w) => {
                self.walk_list(&w.0, out)?;
                self.walk_list(&w.1.list, out)?;
            }
            C::Coprocess(c) => self.walk_command(&c.body, out)?,
        }
        Ok(())
    }
}

/// Walk descends into substitutions found in non-call words and flattens the
/// calls inside them (they become top-level pipelines, not Nested).
pub fn walk_word_substs(w: &NWord, out: &mut Vec<NCall>) {
    for p in w {
        match p {
            WPart::Dbl(inner) => walk_word_substs(inner, out),
            WPart::Subst(stmts) | WPart::ProcSubst(stmts) => walk_stmts(stmts, out),
            WPart::Param(pm) => {
                if let Some(a) = &pm.arg {
                    walk_word_substs(a, out)
                }
            }
            _ => {}
        }
    }
}

pub fn walk_stmts(stmts: &[NStmt], out: &mut Vec<NCall>) {
    for s in stmts {
        match &s.cmd {
            NCmd::None => {}
            NCmd::Call(c) => out.push(c.clone()),
            NCmd::Binary(_, x, y) => walk_stmts(&[(**x).clone(), (**y).clone()], out),
            NCmd::Block(v) | NCmd::Subshell(v) => walk_stmts(v, out),
            NCmd::Compound(cs) => out.extend(cs.iter().cloned()),
        }
        for r in &s.redirs {
            if let Some(t) = &r.target {
                walk_word_substs(t, out);
            }
        }
    }
}
