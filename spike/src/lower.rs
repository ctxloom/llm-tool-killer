//! A transliteration of ltk's Go lowering (frontend/shell/shell.go: lowerer,
//! lowerStmts, lowerCmd, lowerBinary, lowerCompound, lowerCall, expandConfig,
//! literalFallback) onto the neutral AST, plus a deliberately small stand-in for
//! mvdan.cc/sh/expand (Fields/Literal). The output JSON shape matches the oracle.

use crate::neutral::*;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct Script {
    pub pipelines: Vec<Pipeline>,
}
#[derive(Debug, Clone, Default)]
pub struct Pipeline {
    pub conn: &'static str,
    pub cmds: Vec<SimpleCommand>,
}
#[derive(Debug, Clone, Default)]
pub struct SimpleCommand {
    pub assigns: Vec<(String, String)>,
    pub argv: Vec<String>,
    pub redirs: Vec<(String, String)>,
    pub nested: Vec<Script>,
    pub bg: bool,
}

impl Script {
    pub fn to_json(&self) -> Value {
        Value::Array(
            self.pipelines
                .iter()
                .map(|p| {
                    let cmds: Vec<Value> = p
                        .cmds
                        .iter()
                        .map(|c| {
                            let mut m = serde_json::Map::new();
                            m.insert("argv".into(), json!(c.argv));
                            if !c.assigns.is_empty() {
                                m.insert("assigns".into(), json!(c.assigns.iter().map(|(a, b)| vec![a, b]).collect::<Vec<_>>()));
                            }
                            if !c.redirs.is_empty() {
                                m.insert("redirs".into(), json!(c.redirs.iter().map(|(a, b)| vec![a, b]).collect::<Vec<_>>()));
                            }
                            if !c.nested.is_empty() {
                                m.insert("nested".into(), Value::Array(c.nested.iter().map(|n| n.to_json()).collect()));
                            }
                            if c.bg {
                                m.insert("bg".into(), json!(true));
                            }
                            Value::Object(m)
                        })
                        .collect();
                    json!({"conn": p.conn, "cmds": cmds})
                })
                .collect(),
        )
    }
}

pub fn base_env() -> HashMap<String, String> {
    [("HOME", "/home/u"), ("SUBCMD", "test"), ("LTK_TEST_PROGRAM", "git"), ("PATH", "/usr/bin")]
        .into_iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

pub struct Lowerer<'a> {
    base: &'a HashMap<String, String>,
    vars: HashMap<String, String>,
}

pub fn lower(stmts: &[NStmt], base: &HashMap<String, String>) -> Script {
    let mut l = Lowerer { base, vars: HashMap::new() };
    Script { pipelines: l.lower_stmts(stmts) }
}

struct ExpandErr;

impl<'a> Lowerer<'a> {
    fn subshell(&self) -> Lowerer<'a> {
        Lowerer { base: self.base, vars: self.vars.clone() }
    }

    fn lower_stmts(&mut self, stmts: &[NStmt]) -> Vec<Pipeline> {
        let mut out = vec![];
        for (i, st) in stmts.iter().enumerate() {
            let conn = if i == 0 { "" } else { ";" };
            out.extend(self.lower_stmt(st, conn));
        }
        out
    }

    fn lower_stmt(&mut self, st: &NStmt, conn: &'static str) -> Vec<Pipeline> {
        let mut ps = self.lower_cmd(st, conn);
        if st.background {
            for p in &mut ps {
                for c in &mut p.cmds {
                    c.bg = true;
                }
            }
        }
        ps
    }

    fn lower_cmd(&mut self, st: &NStmt, conn: &'static str) -> Vec<Pipeline> {
        match &st.cmd {
            NCmd::None => {
                let mut sc = SimpleCommand::default();
                for r in &st.redirs {
                    let t = self.literal(&mut sc, r.target.as_ref());
                    sc.redirs.push((r.op.clone(), t));
                }
                vec![Pipeline { conn, cmds: vec![sc] }]
            }
            NCmd::Call(c) => vec![Pipeline { conn, cmds: vec![self.lower_call(c, Some(&st.redirs))] }],
            NCmd::Binary(op, x, y) => match op {
                BinOp::Pipe => vec![Pipeline { conn, cmds: self.flatten_pipe(x, y) }],
                BinOp::And => {
                    let mut v = self.lower_stmt(x, conn);
                    v.extend(self.lower_stmt(y, "&&"));
                    v
                }
                BinOp::Or => {
                    let mut v = self.lower_stmt(x, conn);
                    v.extend(self.lower_stmt(y, "||"));
                    v
                }
            },
            NCmd::Block(stmts) => self.lower_group(stmts, conn),
            NCmd::Subshell(stmts) => self.subshell().lower_group(stmts, conn),
            NCmd::Compound(calls) => calls
                .iter()
                .map(|c| Pipeline { conn: ";", cmds: vec![self.lower_call(c, None)] })
                .collect(),
        }
    }

    fn lower_group(&mut self, stmts: &[NStmt], conn: &'static str) -> Vec<Pipeline> {
        let mut ps = self.lower_stmts(stmts);
        if let Some(p) = ps.first_mut() {
            p.conn = conn;
        }
        ps
    }

    fn flatten_pipe(&mut self, x: &NStmt, y: &NStmt) -> Vec<SimpleCommand> {
        let mut v = self.pipe_side(x);
        v.extend(self.pipe_side(y));
        v
    }

    fn pipe_side(&mut self, st: &NStmt) -> Vec<SimpleCommand> {
        if let NCmd::Binary(BinOp::Pipe, x, y) = &st.cmd {
            return self.flatten_pipe(x, y);
        }
        self.lower_stmt(st, "").into_iter().flat_map(|p| p.cmds).collect()
    }

    fn lower_call(&mut self, c: &NCall, redirs: Option<&[NRedir]>) -> SimpleCommand {
        let mut sc = SimpleCommand::default();
        for (name, val) in &c.assigns {
            let v = self.literal(&mut sc, val.as_ref());
            sc.assigns.push((name.clone(), v));
        }
        match self.fields(&mut sc, &c.args) {
            Ok(argv) => sc.argv = argv,
            Err(_) => sc.argv = c.args.iter().map(|w| fallback(w)).filter(|s| !s.is_empty()).collect(),
        }
        if let Some(rs) = redirs {
            for r in rs {
                let t = self.literal(&mut sc, r.target.as_ref());
                sc.redirs.push((r.op.clone(), t));
            }
        }
        if c.args.is_empty() {
            for (n, v) in &sc.assigns {
                if !n.is_empty() {
                    self.vars.insert(n.clone(), v.clone());
                }
            }
        }
        sc
    }

    fn lookup(&self, name: &str) -> Option<String> {
        self.vars.get(name).or_else(|| self.base.get(name)).cloned()
    }

    fn literal(&mut self, sc: &mut SimpleCommand, w: Option<&NWord>) -> String {
        let Some(w) = w else { return String::new() };
        match self.expand_concat(sc, w, true) {
            Ok(s) => s,
            Err(_) => fallback(w),
        }
    }

    /// Expand parts into one string with no field splitting.
    fn expand_concat(&mut self, sc: &mut SimpleCommand, parts: &[WPart], word_start: bool) -> Result<String, ExpandErr> {
        let mut out = String::new();
        for (i, p) in parts.iter().enumerate() {
            out.push_str(&self.part_value(sc, p, word_start && i == 0)?);
        }
        Ok(out)
    }

    fn part_value(&mut self, sc: &mut SimpleCommand, p: &WPart, at_start: bool) -> Result<String, ExpandErr> {
        Ok(match p {
            WPart::Lit(s) | WPart::Quoted(s) => s.clone(),
            WPart::Dbl(inner) => self.expand_concat(sc, inner, false)?,
            WPart::Param(pm) => self.param(sc, pm)?,
            WPart::Subst(stmts) | WPart::ProcSubst(stmts) => {
                let nested = Script { pipelines: self.subshell().lower_stmts(stmts) };
                sc.nested.push(nested);
                String::new()
            }
            WPart::Arith(e) => arith(e, &|n| self.lookup(n)).ok_or(ExpandErr)?.to_string(),
            WPart::Tilde(user) => {
                let _ = at_start;
                match user {
                    None => self.lookup("HOME").unwrap_or_default(),
                    Some(u) => passwd_home(u).ok_or(ExpandErr)?,
                }
            }
            WPart::Unsupported(_) => return Err(ExpandErr),
        })
    }

    fn param(&mut self, sc: &mut SimpleCommand, pm: &Param) -> Result<String, ExpandErr> {
        let val = self.lookup(&pm.name);
        let set = val.is_some();
        let v = val.clone().unwrap_or_default();
        let null_or_unset = !set || (pm.colon && v.is_empty());
        let arg = |me: &mut Self, sc: &mut SimpleCommand| -> Result<String, ExpandErr> {
            match &pm.arg {
                Some(w) => me.expand_concat(sc, w, false),
                None => Ok(String::new()),
            }
        };
        Ok(match &pm.op {
            ParamOp::Plain => v,
            ParamOp::Len => v.chars().count().to_string(),
            ParamOp::Default | ParamOp::Assign => {
                if null_or_unset {
                    arg(self, sc)?
                } else {
                    v
                }
            }
            ParamOp::Alt => {
                if null_or_unset {
                    String::new()
                } else {
                    arg(self, sc)?
                }
            }
            ParamOp::Error => {
                if null_or_unset {
                    return Err(ExpandErr);
                }
                v
            }
            ParamOp::TrimSuffix { longest } => {
                let pat = arg(self, sc)?;
                trim(&v, &pat, false, *longest)
            }
            ParamOp::TrimPrefix { longest } => {
                let pat = arg(self, sc)?;
                trim(&v, &pat, true, *longest)
            }
            ParamOp::Replace { all, repl } => {
                let pat = arg(self, sc)?;
                let r = match repl {
                    Some(w) => self.expand_concat(sc, w, false)?,
                    None => String::new(),
                };
                if pat.contains(['*', '?', '[']) {
                    return Err(ExpandErr);
                }
                if *all { v.replace(&pat, &r) } else { v.replacen(&pat, &r, 1) }
            }
            ParamOp::Substr { offset, len } => {
                let lk = |n: &str| self.lookup(n);
                let off = arith(offset, &lk).ok_or(ExpandErr)?;
                let chars: Vec<char> = v.chars().collect();
                let start = if off < 0 { (chars.len() as i64 + off).max(0) } else { off.min(chars.len() as i64) } as usize;
                let end = match len {
                    Some(l) => {
                        let l = arith(l, &lk).ok_or(ExpandErr)?;
                        if l < 0 { (chars.len() as i64 + l).max(start as i64) as usize } else { (start + l as usize).min(chars.len()) }
                    }
                    None => chars.len(),
                };
                chars[start..end].iter().collect()
            }
            ParamOp::Other => return Err(ExpandErr),
        })
    }

    /// expand.Fields stand-in: brace expansion on fully-unquoted literal words,
    /// IFS splitting of unquoted expansions, empty unquoted fields dropped.
    fn fields(&mut self, sc: &mut SimpleCommand, words: &[NWord]) -> Result<Vec<String>, ExpandErr> {
        let mut out = vec![];
        for w in words {
            if let Some(exp) = brace_expand_word(w) {
                out.extend(exp.into_iter().filter(|s| !s.is_empty()));
                continue;
            }
            let mut cur = String::new();
            let mut has = false;
            for (i, p) in w.iter().enumerate() {
                match p {
                    WPart::Lit(s) => {
                        cur.push_str(s);
                        has |= !s.is_empty();
                    }
                    WPart::Quoted(_) | WPart::Dbl(_) => {
                        cur.push_str(&self.part_value(sc, p, false)?);
                        has = true;
                    }
                    WPart::Tilde(_) => {
                        cur.push_str(&self.part_value(sc, p, i == 0)?);
                        has = true;
                    }
                    _ => {
                        let v = self.part_value(sc, p, false)?;
                        // Split on default IFS whitespace.
                        let ws = |c: char| c == ' ' || c == '\t' || c == '\n';
                        let mut pieces = v.split(ws).peekable();
                        let mut first = true;
                        while let Some(piece) = pieces.next() {
                            if !first && (has || !cur.is_empty()) {
                                out.push(std::mem::take(&mut cur));
                                has = false;
                            }
                            first = false;
                            cur.push_str(piece);
                            has |= !piece.is_empty();
                            let _ = pieces.peek();
                        }
                    }
                }
            }
            if has || !cur.is_empty() {
                out.push(cur);
            }
        }
        Ok(out)
    }
}

/// literalFallback: concatenate literal parts, descending into double quotes.
pub fn fallback(w: &NWord) -> String {
    let mut s = String::new();
    for p in w {
        match p {
            WPart::Lit(t) | WPart::Quoted(t) => s.push_str(t),
            WPart::Dbl(inner) => s.push_str(&fallback(inner)),
            _ => {}
        }
    }
    s
}

fn passwd_home(user: &str) -> Option<String> {
    let pw = std::fs::read_to_string("/etc/passwd").ok()?;
    pw.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.len() > 5 && f[0] == user).then(|| f[5].to_string())
    })
}

fn glob_match(pat: &[char], s: &[char]) -> bool {
    match pat.first() {
        None => s.is_empty(),
        Some('*') => (0..=s.len()).any(|i| glob_match(&pat[1..], &s[i..])),
        Some('?') => !s.is_empty() && glob_match(&pat[1..], &s[1..]),
        Some(c) => !s.is_empty() && s[0] == *c && glob_match(&pat[1..], &s[1..]),
    }
}

fn trim(v: &str, pat: &str, prefix: bool, longest: bool) -> String {
    let s: Vec<char> = v.chars().collect();
    let p: Vec<char> = pat.chars().collect();
    let idx: Vec<usize> = (0..=s.len()).collect();
    let order: Vec<usize> = if longest == prefix { idx.iter().rev().copied().collect() } else { idx };
    for i in order {
        if prefix {
            if glob_match(&p, &s[..i]) {
                return s[i..].iter().collect();
            }
        } else if glob_match(&p, &s[i..]) {
            return s[..i].iter().collect();
        }
    }
    v.to_string()
}

/// Brace-expand a word only if it is entirely unquoted literal text.
fn brace_expand_word(w: &NWord) -> Option<Vec<String>> {
    if w.is_empty() || !w.iter().all(|p| matches!(p, WPart::Lit(_))) {
        return None;
    }
    let s: String = w.iter().map(|p| if let WPart::Lit(t) = p { t.as_str() } else { "" }).collect();
    if !s.contains('{') {
        return None;
    }
    let r = brace(&s);
    if r.len() <= 1 { None } else { Some(r) }
}

fn brace(s: &str) -> Vec<String> {
    let b: Vec<char> = s.chars().collect();
    // find first top-level {...} that contains a top-level comma or ..
    let mut i = 0;
    while i < b.len() {
        if b[i] == '{' {
            let mut depth = 0;
            let mut j = i;
            let mut commas = vec![];
            while j < b.len() {
                match b[j] {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    ',' if depth == 1 => commas.push(j),
                    _ => {}
                }
                j += 1;
            }
            if j >= b.len() {
                return vec![s.to_string()];
            }
            let pre: String = b[..i].iter().collect();
            let body: String = b[i + 1..j].iter().collect();
            let post: String = b[j + 1..].iter().collect();
            let mut alts: Vec<String> = vec![];
            if !commas.is_empty() {
                let mut last = i + 1;
                for &c in &commas {
                    alts.push(b[last..c].iter().collect());
                    last = c + 1;
                }
                alts.push(b[last..j].iter().collect());
            } else if let Some((a, z)) = body.split_once("..") {
                if let (Ok(a), Ok(z)) = (a.parse::<i64>(), z.parse::<i64>()) {
                    let step = if a <= z { 1 } else { -1 };
                    let mut k = a;
                    loop {
                        alts.push(k.to_string());
                        if k == z {
                            break;
                        }
                        k += step;
                    }
                } else if a.chars().count() == 1 && z.chars().count() == 1 {
                    let (a, z) = (a.chars().next().unwrap() as u32, z.chars().next().unwrap() as u32);
                    let r: Vec<u32> = if a <= z { (a..=z).collect() } else { (z..=a).rev().collect() };
                    alts.extend(r.into_iter().filter_map(char::from_u32).map(String::from));
                }
            }
            if alts.is_empty() {
                // not an expansion; keep scanning after it
                let rest = brace(&post);
                return rest.into_iter().map(|r| format!("{pre}{{{body}}}{r}")).collect();
            }
            let mut out = vec![];
            for a in alts {
                for r in brace(&format!("{a}{post}")) {
                    for p in [pre.clone()] {
                        out.push(format!("{p}{r}"));
                    }
                }
            }
            return out;
        }
        i += 1;
    }
    vec![s.to_string()]
}

/// A tiny integer arithmetic evaluator: + - * / % ( ) numbers and names.
pub fn arith(e: &str, lookup: &dyn Fn(&str) -> Option<String>) -> Option<i64> {
    let toks: Vec<String> = {
        let mut t = vec![];
        let c: Vec<char> = e.chars().collect();
        let mut i = 0;
        while i < c.len() {
            let ch = c[i];
            if ch.is_whitespace() {
                i += 1;
            } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' {
                let st = i;
                while i < c.len() && (c[i].is_ascii_alphanumeric() || c[i] == '_' || c[i] == '$') {
                    i += 1;
                }
                t.push(c[st..i].iter().collect());
            } else if "+-*/%()".contains(ch) {
                t.push(ch.to_string());
                i += 1;
            } else {
                return None;
            }
        }
        t
    };
    fn expr(t: &[String], i: &mut usize, lk: &dyn Fn(&str) -> Option<String>) -> Option<i64> {
        let mut v = term(t, i, lk)?;
        while *i < t.len() && (t[*i] == "+" || t[*i] == "-") {
            let op = t[*i].clone();
            *i += 1;
            let r = term(t, i, lk)?;
            v = if op == "+" { v + r } else { v - r };
        }
        Some(v)
    }
    fn term(t: &[String], i: &mut usize, lk: &dyn Fn(&str) -> Option<String>) -> Option<i64> {
        let mut v = atom(t, i, lk)?;
        while *i < t.len() && (t[*i] == "*" || t[*i] == "/" || t[*i] == "%") {
            let op = t[*i].clone();
            *i += 1;
            let r = atom(t, i, lk)?;
            v = match op.as_str() {
                "*" => v * r,
                "/" => v.checked_div(r)?,
                _ => v.checked_rem(r)?,
            };
        }
        Some(v)
    }
    fn atom(t: &[String], i: &mut usize, lk: &dyn Fn(&str) -> Option<String>) -> Option<i64> {
        let tok = t.get(*i)?.clone();
        *i += 1;
        if tok == "(" {
            let v = expr(t, i, lk)?;
            if t.get(*i)? != ")" {
                return None;
            }
            *i += 1;
            return Some(v);
        }
        if tok == "-" {
            return Some(-atom(t, i, lk)?);
        }
        if let Ok(n) = tok.parse::<i64>() {
            return Some(n);
        }
        let name = tok.trim_start_matches('$');
        let v = lk(name).unwrap_or_default();
        Some(v.trim().parse::<i64>().unwrap_or(0))
    }
    let mut i = 0;
    if toks.is_empty() {
        return Some(0);
    }
    let v = expr(&toks, &mut i, lookup)?;
    (i == toks.len()).then_some(v)
}
