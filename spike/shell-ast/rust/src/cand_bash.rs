//! ltk_ast.so (bash 5.2's own parser) JSON -> neutral AST.
//!
//! bash gives the structure (lists, pipelines, compounds, redirects, here-doc
//! bodies, assignment flags) and, for every `$(`, backquote and `<(`/`>(`,
//! a separately parsed tree. bash does not split a word into parts until it
//! expands it, so each word's raw text goes through brush's word parser for
//! the pieces (quotes, `$x`, `${x:-y}`), and each substitution piece is
//! replaced by bash's own tree for it.

use crate::neutral::*;
use brush_parser::word::{self as bw, Parameter, ParameterExpr, ParameterTestType, WordPiece};
use serde_json::Value;
use std::cell::RefCell;

const W_ASSIGNMENT: i64 = 1 << 2;
const W_COMPASSIGN: i64 = 1 << 15;
const CMD_TIME_PIPELINE: i64 = 0x80;

#[derive(Default, Debug, Clone)]
pub struct Stats {
    /// A substitution brush found in a word whose text did not match the
    /// next one bash found (bash's tree is used, matched by position).
    pub sub_text_mismatch: usize,
    /// A substitution brush found that bash did not (none left to pair with).
    pub sub_missing: usize,
    /// A word bash accepted that brush's word parser refused.
    pub word_parse_fail: usize,
}

pub struct Conv {
    opts: brush_parser::ParserOptions,
    /// Close the here-doc gap: a here-doc body's substitutions become nested
    /// commands of the redirect (Go's lowering drops them).
    pub fix_heredoc: bool,
    pub stats: RefCell<Stats>,
}

type R<T> = Result<T, String>;

/// The substitutions bash found in one word, consumed as brush meets them.
struct Subs<'a> {
    v: &'a [Value],
    used: RefCell<Vec<bool>>,
}

impl<'a> Subs<'a> {
    fn new(v: &'a [Value]) -> Self {
        Subs { v, used: RefCell::new(vec![false; v.len()]) }
    }
    fn take(&self, text: &str, st: &RefCell<Stats>) -> Option<&'a Value> {
        let mut used = self.used.borrow_mut();
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(i) = (0..self.v.len()).find(|&i| !used[i] && norm(self.v[i]["src"].as_str().unwrap_or("")) == norm(text)) {
            used[i] = true;
            return Some(&self.v[i]);
        }
        let i = (0..self.v.len()).find(|&i| !used[i])?;
        used[i] = true;
        st.borrow_mut().sub_text_mismatch += 1;
        Some(&self.v[i])
    }
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn flags(v: &Value) -> i64 {
    v["flags"].as_i64().unwrap_or(0)
}
fn arr(v: &Value) -> &[Value] {
    v.as_array().map(|a| a.as_slice()).unwrap_or(&[])
}

impl Conv {
    pub fn new(fix_heredoc: bool) -> Self {
        Conv { opts: brush_parser::ParserOptions::default(), fix_heredoc, stats: RefCell::new(Stats::default()) }
    }

    /// One ltk_ast response ({"ok":..,"ast":..} or a substitution object).
    pub fn script(&self, resp: &Value) -> R<Vec<NStmt>> {
        if resp["ok"] != Value::Bool(true) {
            return Err(format!("{} {}", s(&resp["error"]), s(&resp["diag"]).trim()));
        }
        if resp["ast"].is_null() {
            return Ok(vec![]);
        }
        self.stmts(&resp["ast"])
    }

    fn stmts(&self, c: &Value) -> R<Vec<NStmt>> {
        if s(&c["t"]) == "list" { self.list(c) } else { Ok(vec![self.cmd(c)?]) }
    }

    fn stmt(st: NCmd) -> NStmt {
        NStmt { cmd: st, redirs: vec![], background: false }
    }

    /// Rebuild ; & && || | precedence from bash's flattened chain.
    fn list(&self, c: &Value) -> R<Vec<NStmt>> {
        if flags(c) & CMD_TIME_PIPELINE != 0 {
            return Ok(vec![self.timed(c)?]);
        }
        let items = arr(&c["items"]);
        let ops = arr(&c["ops"]);
        let mut out = vec![];
        let mut ao: Option<NStmt> = None;
        let mut pending: Option<BinOp> = None;
        let mut pipe: Option<NStmt> = None;
        for (i, it) in items.iter().enumerate() {
            let st = self.item(it)?;
            pipe = Some(match pipe.take() {
                None => st,
                Some(p) => Self::stmt(NCmd::Binary(BinOp::Pipe, Box::new(p), Box::new(st))),
            });
            let op = ops.get(i).map(s).unwrap_or("");
            if op == "|" {
                continue;
            }
            let p = pipe.take().unwrap();
            ao = Some(match (ao.take(), pending.take()) {
                (None, _) => p,
                (Some(a), Some(o)) => Self::stmt(NCmd::Binary(o, Box::new(a), Box::new(p))),
                (Some(_), None) => unreachable!(),
            });
            match op {
                "&&" => pending = Some(BinOp::And),
                "||" => pending = Some(BinOp::Or),
                ";" | "&" | "" => {
                    let mut st = ao.take().unwrap();
                    st.background = op == "&";
                    out.push(st);
                }
                other => return Err(format!("unknown connector {other}")),
            }
        }
        if pipe.is_some() || ao.is_some() || pending.is_some() {
            return Err("dangling connector".into());
        }
        Ok(out)
    }

    fn item(&self, it: &Value) -> R<NStmt> {
        let mut v = self.stmts(it)?;
        if v.len() == 1 { Ok(v.remove(0)) } else { Ok(Self::stmt(NCmd::Block(v))) }
    }

    fn timed(&self, c: &Value) -> R<NStmt> {
        // mvdan: TimeClause -> lowerCompound (Walk for calls).
        let mut calls = vec![];
        let mut c2 = c.clone();
        c2["flags"] = Value::from(flags(c) & !CMD_TIME_PIPELINE);
        self.walk(&c2, &mut calls)?;
        Ok(Self::stmt(NCmd::Compound(calls)))
    }

    fn cmd(&self, c: &Value) -> R<NStmt> {
        if flags(c) & CMD_TIME_PIPELINE != 0 {
            return self.timed(c);
        }
        Ok(match s(&c["t"]) {
            "simple" => self.simple(c)?,
            "list" => self.item(c)?,
            "group" => NStmt { cmd: NCmd::Block(self.stmts(&c["body"])?), redirs: self.redirs(&c["redirs"])?, background: false },
            "subshell" => {
                NStmt { cmd: NCmd::Subshell(self.stmts(&c["body"])?), redirs: self.redirs(&c["redirs"])?, background: false }
            }
            "function" | "cond" => {
                let mut calls = vec![];
                self.walk(c, &mut calls)?;
                Self::stmt(NCmd::Compound(calls))
            }
            _ => {
                let mut calls = vec![];
                self.walk_compound(c, &mut calls)?;
                NStmt { cmd: NCmd::Compound(calls), redirs: self.redirs(&c["redirs"])?, background: false }
            }
        })
    }

    /// Split a simple command's words into leading assignments and the rest.
    fn split_words<'a>(c: &'a Value) -> (Vec<&'a Value>, Vec<&'a Value>) {
        let words = arr(&c["words"]);
        let n = words.iter().take_while(|w| w["f"].as_i64().unwrap_or(0) & W_ASSIGNMENT != 0).count();
        (words[..n].iter().collect(), words[n..].iter().collect())
    }

    fn simple(&self, c: &Value) -> R<NStmt> {
        let (assigns, args) = Self::split_words(c);
        let name = args.first().map(|w| s(&w["w"]));
        if name.is_some_and(|n| is_decl_builtin(n) || n == "let") {
            // mvdan: DeclClause / LetClause -> lowerCompound.
            let mut calls = vec![];
            for w in assigns.iter().chain(args.iter()) {
                crate::cand_brush::walk_word_substs(&self.word(w)?, &mut calls);
            }
            return Ok(Self::stmt(NCmd::Compound(calls)));
        }
        let mut call = NCall::default();
        for a in assigns {
            call.assigns.push(self.assign(a)?);
        }
        for w in args {
            call.args.push(self.word(w)?);
        }
        let redirs = self.redirs(&c["sredirs"])?;
        let cmd = if call.args.is_empty() && call.assigns.is_empty() { NCmd::None } else { NCmd::Call(call) };
        Ok(NStmt { cmd, redirs, background: false })
    }

    fn assign(&self, w: &Value) -> R<(String, Option<NWord>)> {
        let text = s(&w["w"]);
        let b = text.as_bytes();
        let mut i = 0;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
            i += 1;
        }
        let name = text[..i].to_string();
        if i < b.len() && b[i] == b'[' {
            let mut depth = 0;
            while i < b.len() {
                match b[i] {
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
        if i < b.len() && b[i] == b'+' {
            i += 1;
        }
        if i >= b.len() || b[i] != b'=' {
            return Err(format!("not an assignment: {text:?}"));
        }
        let raw = &text[i + 1..];
        if w["f"].as_i64().unwrap_or(0) & W_COMPASSIGN != 0 {
            return Ok((name, None)); // mvdan: Assign.Value nil for arrays
        }
        let subs = Subs::new(arr(&w["subs"]));
        Ok((name, Some(self.raw_word(raw, &subs)?)))
    }

    fn redirs(&self, r: &Value) -> R<Vec<NRedir>> {
        arr(r).iter().map(|r| self.redir(r)).collect()
    }

    fn redir(&self, r: &Value) -> R<NRedir> {
        let fd = r["fd"].as_i64().unwrap_or(-1);
        let lit = |t: String| Some(vec![WPart::Lit(t)]);
        let dest = || r["dest"].as_i64().unwrap_or(0).to_string();
        let (op, target) = match s(&r["i"]) {
            "r_output_direction" => (">", self.opt_target(r)?),
            "r_input_direction" | "r_inputa_direction" => ("<", self.opt_target(r)?),
            "r_appending_to" => (">>", self.opt_target(r)?),
            "r_input_output" => ("<>", self.opt_target(r)?),
            "r_output_force" => (">|", self.opt_target(r)?),
            "r_err_and_out" => ("&>", self.opt_target(r)?),
            "r_append_err_and_out" => ("&>>", self.opt_target(r)?),
            "r_reading_string" => ("<<<", self.opt_target(r)?),
            "r_duplicating_input" => ("<&", lit(dest())),
            "r_duplicating_output" => (">&", lit(dest())),
            "r_duplicating_input_word" => ("<&", self.opt_target(r)?),
            "r_duplicating_output_word" => (">&", self.opt_target(r)?),
            "r_move_input" => ("<&", lit(format!("{}-", dest()))),
            "r_move_output" => (">&", lit(format!("{}-", dest()))),
            "r_move_input_word" => ("<&", self.opt_target(r)?.map(|mut w| {
                w.push(WPart::Lit("-".into()));
                w
            })),
            "r_move_output_word" => (">&", self.opt_target(r)?.map(|mut w| {
                w.push(WPart::Lit("-".into()));
                w
            })),
            // bash folds <&- and >&- into one instruction; the fd tells them apart.
            "r_close_this" => (if fd == 0 { "<&" } else { ">&" }, lit("-".into())),
            "r_reading_until" | "r_deblank_reading_until" => {
                let op = if s(&r["i"]) == "r_reading_until" { "<<" } else { "<<-" };
                let mut w = vec![WPart::Lit(s(&r["eof"]).to_string())];
                if self.fix_heredoc {
                    for sub in arr(&r["subs"]) {
                        w.push(self.subst_part(sub)?);
                    }
                }
                (op, Some(w))
            }
            other => return Err(format!("redirect {other}")),
        };
        Ok(NRedir { op: op.into(), target })
    }

    fn opt_target(&self, r: &Value) -> R<Option<NWord>> {
        if r["target"].is_null() { Ok(None) } else { Ok(Some(self.word(&r["target"])?)) }
    }

    fn subst_part(&self, sub: &Value) -> R<WPart> {
        let stmts = self.script(sub)?;
        Ok(match s(&sub["k"]) {
            "<(" | ">(" => WPart::ProcSubst(stmts),
            _ => WPart::Subst(stmts),
        })
    }

    pub fn word(&self, w: &Value) -> R<NWord> {
        let text = s(&w["w"]);
        let subs_v = arr(&w["subs"]);
        // A process substitution is a word of its own in bash's tree.
        if subs_v.len() == 1 && (text.starts_with("<(") || text.starts_with(">(")) && text.ends_with(')') && s(&subs_v[0]["k"]) == &text[..2] {
            return Ok(vec![self.subst_part(&subs_v[0])?]);
        }
        let subs = Subs::new(subs_v);
        let r = self.raw_word(text, &subs)?;
        let left = subs.used.borrow().iter().filter(|u| !**u).count();
        if left > 0 {
            // bash saw a substitution brush's word parser did not (e.g. a
            // mid-word <(..)): keep it, so its commands are not lost.
            let mut r = r;
            for (i, u) in subs.used.borrow().iter().enumerate() {
                if !u {
                    r.push(self.subst_part(&subs_v[i])?);
                }
            }
            return Ok(r);
        }
        Ok(r)
    }

    fn raw_word(&self, raw: &str, subs: &Subs) -> R<NWord> {
        let pieces = match bw::parse(raw, &self.opts) {
            Ok(p) => p,
            Err(_) => {
                self.stats.borrow_mut().word_parse_fail += 1;
                return Ok(vec![WPart::Unsupported(format!("word {raw:?}"))]);
            }
        };
        pieces.iter().map(|p| self.piece(&p.piece, false, subs)).collect()
    }

    fn piece(&self, p: &WordPiece, in_dq: bool, subs: &Subs) -> R<WPart> {
        Ok(match p {
            WordPiece::Text(t) => WPart::Lit(t.clone()),
            WordPiece::SingleQuotedText(t) => WPart::Quoted(t.clone()),
            WordPiece::AnsiCQuotedText(t) => WPart::Quoted(decode_ansi_c(t)),
            WordPiece::DoubleQuotedSequence(v) | WordPiece::GettextDoubleQuotedSequence(v) => {
                WPart::Dbl(v.iter().map(|p| self.piece(&p.piece, true, subs)).collect::<R<_>>()?)
            }
            WordPiece::TildeExpansion(t) => match t {
                bw::TildeExpr::Home => WPart::Tilde(None),
                bw::TildeExpr::UserHome(u) => WPart::Tilde(Some(u.clone())),
                _ => WPart::Unsupported("tilde".into()),
            },
            WordPiece::ParameterExpansion(pe) => self.param(pe, subs)?,
            WordPiece::CommandSubstitution(t) | WordPiece::BackquotedCommandSubstitution(t) => match subs.take(t, &self.stats) {
                Some(sub) => self.subst_part(sub)?,
                None => {
                    self.stats.borrow_mut().sub_missing += 1;
                    return Err(format!("bash found no substitution for {t:?}"));
                }
            },
            WordPiece::EscapeSequence(t) => {
                if in_dq {
                    WPart::Lit(unescape_dquoted(t))
                } else {
                    WPart::Lit(unescape_unquoted(t))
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

    fn opt_word(&self, w: &Option<String>, subs: &Subs) -> R<Option<NWord>> {
        w.as_ref().map(|w| self.raw_word(w, subs)).transpose()
    }

    fn param(&self, pe: &ParameterExpr, subs: &Subs) -> R<WPart> {
        let mk = |parameter: &Parameter, op: ParamOp, colon: bool, arg: Option<NWord>| {
            WPart::Param(Param { name: Self::pname(parameter), op, colon, arg })
        };
        let colon = |t: &ParameterTestType| matches!(t, ParameterTestType::UnsetOrNull);
        Ok(match pe {
            ParameterExpr::Parameter { parameter, indirect: false } => mk(parameter, ParamOp::Plain, false, None),
            ParameterExpr::UseDefaultValues { parameter, indirect: false, test_type, default_value } => {
                mk(parameter, ParamOp::Default, colon(test_type), self.opt_word(default_value, subs)?)
            }
            ParameterExpr::AssignDefaultValues { parameter, indirect: false, test_type, default_value } => {
                mk(parameter, ParamOp::Assign, colon(test_type), self.opt_word(default_value, subs)?)
            }
            ParameterExpr::UseAlternativeValue { parameter, indirect: false, test_type, alternative_value } => {
                mk(parameter, ParamOp::Alt, colon(test_type), self.opt_word(alternative_value, subs)?)
            }
            ParameterExpr::IndicateErrorIfNullOrUnset { parameter, indirect: false, test_type, .. } => {
                mk(parameter, ParamOp::Error, colon(test_type), None)
            }
            ParameterExpr::ParameterLength { parameter, indirect: false } => mk(parameter, ParamOp::Len, false, None),
            ParameterExpr::RemoveSmallestSuffixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimSuffix { longest: false }, false, self.opt_word(pattern, subs)?)
            }
            ParameterExpr::RemoveLargestSuffixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimSuffix { longest: true }, false, self.opt_word(pattern, subs)?)
            }
            ParameterExpr::RemoveSmallestPrefixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimPrefix { longest: false }, false, self.opt_word(pattern, subs)?)
            }
            ParameterExpr::RemoveLargestPrefixPattern { parameter, indirect: false, pattern } => {
                mk(parameter, ParamOp::TrimPrefix { longest: true }, false, self.opt_word(pattern, subs)?)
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
                    let pat = self.raw_word(pattern, subs)?;
                    mk(parameter, ParamOp::Replace { all, repl: self.opt_word(replacement, subs)? }, false, Some(pat))
                }
            }
            other => WPart::Unsupported(format!("{other:?}")),
        })
    }

    // ---- syntax.Walk stand-in: collect CallExprs in pre-order, stop at each.

    fn walk_words(&self, ws: &Value, out: &mut Vec<NCall>) -> R<()> {
        for w in arr(ws) {
            crate::cand_brush::walk_word_substs(&self.word(w)?, out);
        }
        Ok(())
    }

    fn walk_redirs(&self, r: &Value, out: &mut Vec<NCall>) -> R<()> {
        for r in self.redirs(r)? {
            if let Some(t) = &r.target {
                crate::cand_brush::walk_word_substs(t, out);
            }
        }
        Ok(())
    }

    fn walk(&self, c: &Value, out: &mut Vec<NCall>) -> R<()> {
        if c.is_null() {
            return Ok(());
        }
        match s(&c["t"]) {
            "simple" => {
                let (_, args) = Self::split_words(c);
                if args.first().is_some_and(|w| is_decl_builtin(s(&w["w"])) || s(&w["w"]) == "let") {
                    return self.walk_words(&c["words"], out);
                }
                let st = self.simple(c)?;
                if let NCmd::Call(call) = st.cmd {
                    out.push(call);
                }
                for r in &st.redirs {
                    if let Some(t) = &r.target {
                        crate::cand_brush::walk_word_substs(t, out);
                    }
                }
            }
            "list" => {
                for it in arr(&c["items"]) {
                    self.walk(it, out)?;
                }
            }
            "function" => self.walk(&c["body"], out)?,
            "cond" => self.walk_cond(&c["cond"], out)?,
            _ => {
                self.walk_compound(c, out)?;
                self.walk_redirs(&c["redirs"], out)?;
            }
        }
        Ok(())
    }

    fn walk_cond(&self, c: &Value, out: &mut Vec<NCall>) -> R<()> {
        if c.is_null() {
            return Ok(());
        }
        if s(&c["ct"]) == "term" && !c["op"].is_null() {
            crate::cand_brush::walk_word_substs(&self.word(&c["op"])?, out);
        }
        self.walk_cond(&c["l"], out)?;
        self.walk_cond(&c["r"], out)
    }

    fn walk_compound(&self, c: &Value, out: &mut Vec<NCall>) -> R<()> {
        match s(&c["t"]) {
            "group" | "subshell" | "function" | "coproc" => self.walk(&c["body"], out)?,
            "for" | "select" => {
                self.walk_words(&c["list"], out)?;
                self.walk(&c["body"], out)?;
            }
            "arith_for" => {
                for k in ["init", "test", "step"] {
                    self.walk_words(&c[k], out)?;
                }
                self.walk(&c["body"], out)?;
            }
            "case" => {
                crate::cand_brush::walk_word_substs(&self.word(&c["word"])?, out);
                for cl in arr(&c["clauses"]) {
                    self.walk_words(&cl["pats"], out)?;
                    self.walk(&cl["body"], out)?;
                }
            }
            "if" => {
                self.walk(&c["test"], out)?;
                self.walk(&c["then"], out)?;
                self.walk(&c["else"], out)?;
            }
            "while" | "until" => {
                self.walk(&c["test"], out)?;
                self.walk(&c["body"], out)?;
            }
            "arith" => self.walk_words(&c["exp"], out)?,
            "cond" => self.walk_cond(&c["cond"], out)?,
            "simple" | "list" => self.walk(c, out)?,
            other => return Err(format!("unknown command type {other}")),
        }
        Ok(())
    }
}
