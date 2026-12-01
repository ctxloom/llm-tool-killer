//! Words expanded as mvdan's expander (mvdan.cc/sh/v3 v3.14.1, expand/)
//! expands them for Go ltk, against an environment it cannot write to:
//! fields for argv (`Fields`: braces, then each word's fields split on
//! IFS, empty unquoted ones dropped), one string for an assignment or a
//! redirect target (`Literal`), a here-document body (`Document`).
//! Substitutions are lowered as nested scripts and expand to nothing; an
//! assignment by expansion (`${x:=v}`, `$((x=1))`) fails, as it does in
//! Go, and the word takes the literal fallback.
//!
//! Go reads every variable through a function, so a variable set to ""
//! is unset, and IFS is never empty. The port adds arrays (a closed gap),
//! which Go's environment never has.
//!
//! No value grows past [`VALUE_LIMIT`]: one that would fails, and takes
//! the literal fallback (L3).

use std::collections::BTreeMap;

use command_graph::Script;

use crate::arith;
use crate::lower::{Lowerer, Value};
use crate::pattern;
use crate::syntax::{Arith, ExpOp, Index, ParamExp, ParamOp, Part, Word};
use crate::VALUE_LIMIT;

/// An expansion that failed: the word takes the literal fallback.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Fail;

type R<T> = Result<T, Fail>;

/// How a field part was quoted.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Quote {
    None,
    Double,
    Heredoc,
    Single,
}

#[derive(Clone, Debug)]
struct FieldPart {
    val: String,
    quote: Quote,
}

fn part(val: impl Into<String>, quote: Quote) -> FieldPart {
    FieldPart {
        val: val.into(),
        quote,
    }
}

/// A variable as the expander sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Var {
    Unset,
    Str(String),
    Array(BTreeMap<i64, String>),
}

impl Var {
    fn is_set(&self) -> bool {
        !matches!(self, Var::Unset)
    }

    /// mvdan's Variable.String: an array's element 0.
    fn string(&self) -> String {
        match self {
            Var::Unset => String::new(),
            Var::Str(s) => s.clone(),
            Var::Array(a) => a.get(&0).cloned().unwrap_or_default(),
        }
    }
}

/// The field separators: a pattern matching any one of IFS's characters,
/// so a long value is split by the engine, not a loop over its
/// characters.
struct Ifs(Option<regex::Regex>);

impl Ifs {
    fn compile(ifs: &str) -> Option<regex::Regex> {
        let class: String = ifs.chars().map(|c| regex::escape(&c.to_string())).collect();
        pattern::compile(&format!("[{class}]"))
    }

    /// Where the separators in `val` are.
    fn separators<'v>(&'v self, val: &'v str) -> impl Iterator<Item = std::ops::Range<usize>> + 'v {
        self.0
            .iter()
            .flat_map(move |rx| rx.find_iter(val).map(|m| m.range()))
    }
}

/// The fields of one word being built (mvdan's wordFields' state): the
/// fields made, the one in progress, and whether a quoted part allows it
/// to be empty.
struct Fields {
    ifs: Ifs,
    fields: Vec<Vec<FieldPart>>,
    cur: Vec<FieldPart>,
    allow_empty: bool,
}

impl Fields {
    fn new(ifs: Ifs) -> Fields {
        Fields {
            ifs,
            fields: Vec::new(),
            cur: Vec::new(),
            allow_empty: false,
        }
    }

    fn push(&mut self, p: FieldPart) {
        self.cur.push(p);
    }

    /// The field in progress ended.
    fn flush(&mut self) {
        if !self.cur.is_empty() {
            self.fields.push(std::mem::take(&mut self.cur));
        }
    }

    /// Unquoted literal text, an escaped character quoted so it is no
    /// pattern; a trailing backslash is kept.
    fn lit(&mut self, mut s: &str) {
        while let Some(b) = s.find('\\').filter(|b| *b + 1 < s.len()) {
            let next = s[b + 1..].chars().next().map_or(1, char::len_utf8);
            self.push(part(&s[..b], Quote::None));
            self.push(part(&s[b + 1..b + 1 + next], Quote::Single));
            s = &s[b + 1 + next..];
        }
        self.push(part(s, Quote::None));
    }

    /// An expansion's value, split on IFS (mvdan's splitAdd).
    fn split(&mut self, val: &str) {
        let mut start = 0;
        let separators: Vec<std::ops::Range<usize>> = self.ifs.separators(val).collect();
        for sep in separators {
            if start < sep.start {
                self.push(part(&val[start..sep.start], Quote::None));
            }
            self.flush();
            start = sep.end;
        }
        if start < val.len() {
            self.push(part(&val[start..], Quote::None));
        }
    }

    /// A list's elements, each beginning a field of its own.
    fn elems(&mut self, elems: Vec<String>, mut each: impl FnMut(&mut Fields, String)) {
        for (i, elem) in elems.into_iter().enumerate() {
            if i > 0 {
                self.flush();
            }
            each(self, elem);
        }
    }

    fn finish(mut self) -> Vec<Vec<FieldPart>> {
        self.flush();
        if self.allow_empty && self.fields.is_empty() {
            self.fields.push(self.cur);
        }
        self.fields
    }
}

fn capped(s: String) -> R<String> {
    if s.len() > VALUE_LIMIT {
        return Err(Fail);
    }
    Ok(s)
}

fn join(parts: &[FieldPart]) -> String {
    parts.iter().map(|p| p.val.as_str()).collect()
}

/// Whether `s` is a shell name (mvdan's syntax.ValidName).
fn valid_name(s: &str) -> bool {
    let mut chars = s.chars();
    matches!(chars.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

impl Lowerer<'_> {
    // ---- The environment -------------------------------------------

    /// The variable `name`: the script's, else the environment's; ""
    /// is unset (Go's FuncEnviron).
    fn var(&self, name: &str) -> Var {
        if let Some(value) = self.vars.get(name) {
            return match &**value {
                Value::Str(s) if s.is_empty() => Var::Unset,
                Value::Str(s) => Var::Str(s.clone()),
                Value::Array(a) => Var::Array(a.clone()),
            };
        }
        match self.env.var(name) {
            Some(s) if !s.is_empty() => Var::Str(s),
            _ => Var::Unset,
        }
    }

    fn ifs(&self) -> String {
        match self.var("IFS") {
            Var::Unset => " \t\n".to_string(),
            v => v.string(),
        }
    }

    /// The separators for the IFS now in force, compiled once for as long
    /// as it stays the same.
    fn separators(&mut self) -> Ifs {
        let ifs = self.ifs();
        match &self.separators {
            Some((cached, rx)) if *cached == ifs => Ifs(rx.clone()),
            _ => {
                let rx = Ifs::compile(&ifs);
                self.separators = Some((ifs, rx.clone()));
                Ifs(rx)
            }
        }
    }

    fn ifs_join(&self, elems: &[String]) -> String {
        Joiner {
            star: true,
            ifs: self.ifs(),
        }
        .join(elems)
    }

    // ---- The entry points ------------------------------------------

    /// A word as an assignment value or a redirect target, or Go's literal
    /// fallback when it fails.
    pub(crate) fn literal_or_fallback(&mut self, word: &Word, nested: &mut Vec<Script>) -> String {
        self.literal(word, nested)
            .unwrap_or_else(|Fail| crate::lower::fallback(word))
    }

    /// mvdan's Literal.
    pub(crate) fn literal(&mut self, word: &Word, nested: &mut Vec<Script>) -> R<String> {
        let field = self.word_field(word, Quote::None, nested)?;
        capped(join(&field))
    }

    /// mvdan's Document: a here-document body.
    pub(crate) fn document(&mut self, word: &Word, nested: &mut Vec<Script>) -> R<String> {
        let field = self.word_field(word, Quote::Heredoc, nested)?;
        capped(join(&field))
    }

    /// mvdan's Pattern: the quoted parts' pattern characters escaped.
    fn pattern(&mut self, word: &Word, nested: &mut Vec<Script>) -> R<String> {
        let field = self.word_field(word, Quote::None, nested)?;
        let mut out = String::new();
        for p in field {
            if p.quote > Quote::None {
                out.push_str(&pattern::quote_meta(&p.val));
            } else {
                out.push_str(&p.val);
            }
        }
        capped(out)
    }

    /// mvdan's Fields: the words of a command, as its argv.
    pub(crate) fn fields(&mut self, words: &[Word], nested: &mut Vec<Script>) -> R<Vec<String>> {
        let mut out = Vec::new();
        let mut size = 0usize;
        let mut add = |out: &mut Vec<String>, field: String| -> R<()> {
            size = size.saturating_add(field.len() + 1);
            if size > VALUE_LIMIT {
                return Err(Fail);
            }
            out.push(field);
            Ok(())
        };
        for word in words {
            let expanded = match crate::braces::expand(word)? {
                Some(words) => words,
                None => vec![word.clone()],
            };
            for w in &expanded {
                for field in self.word_fields(w, nested)? {
                    add(&mut out, join(&field))?;
                }
            }
        }
        Ok(out)
    }

    // ---- Fields and parts ------------------------------------------

    /// mvdan's expandUser: a leading `~` or `~name` (up to the first `/`)
    /// as a home directory; the prefix, and the rest of the text.
    fn expand_user(&self, field: &str, more: bool) -> (String, String) {
        let Some(name) = field.strip_prefix('~') else {
            return (String::new(), field.to_string());
        };
        let slash = name.find('/');
        if slash.is_none() && more {
            return (String::new(), field.to_string());
        }
        let (name, rest) = match slash {
            Some(i) => (&name[..i], name[i..].to_string()),
            None => (name, String::new()),
        };
        if name.is_empty() {
            return match self.var("HOME") {
                Var::Unset => (String::new(), field.to_string()),
                home => (home.string(), rest),
            };
        }
        match self.env.home_of(name) {
            Some(home) => (home, rest),
            None => (String::new(), field.to_string()),
        }
    }

    /// mvdan's wordField: one field's parts, no splitting.
    fn word_field(
        &mut self,
        parts: &[Part],
        ql: Quote,
        nested: &mut Vec<Script>,
    ) -> R<Vec<FieldPart>> {
        let mut field = Vec::new();
        for (i, wp) in parts.iter().enumerate() {
            match wp {
                Part::Lit(s) => {
                    let mut s = s.clone();
                    if i == 0 && ql == Quote::None {
                        let (prefix, rest) = self.expand_user(&s, parts.len() > 1);
                        if !prefix.is_empty() {
                            s = prefix + &rest;
                        }
                    }
                    if matches!(ql, Quote::Double | Quote::Heredoc) && s.contains('\\') {
                        s = unescape_quoted(&s, ql == Quote::Double);
                    }
                    if let Some(cut) = s.find('\0') {
                        s.truncate(cut);
                    }
                    field.push(part(s, Quote::None));
                }
                Part::Sgl { text, dollar } => {
                    field.push(part(sgl(text, *dollar), Quote::Single));
                }
                Part::Dbl(inner) => {
                    for mut p in self.word_field(inner, Quote::Double, nested)? {
                        p.quote = Quote::Double;
                        field.push(p);
                    }
                }
                Part::Param(pe) => field.push(part(self.param_exp(pe, nested)?, Quote::None)),
                Part::CmdSubst(stmts) | Part::ProcSubst(stmts) => {
                    nested.push(self.nested(stmts));
                    field.push(part("", Quote::None));
                }
                Part::Arith(a) => {
                    field.push(part(self.arithm(a, nested)?.to_string(), Quote::None))
                }
                Part::ExtGlob(op, pat) => field.push(part(format!("{op}({pat})"), Quote::None)),
            }
        }
        Ok(field)
    }

    /// mvdan's wordFields: a word's fields, split on IFS.
    fn word_fields(&mut self, parts: &[Part], nested: &mut Vec<Script>) -> R<Vec<Vec<FieldPart>>> {
        let mut out = Fields::new(self.separators());
        for (i, wp) in parts.iter().enumerate() {
            match wp {
                Part::Lit(s) => {
                    if i == 0 {
                        let (prefix, rest) = self.expand_user(s, parts.len() > 1);
                        out.push(part(prefix, Quote::Single));
                        out.lit(&rest);
                    } else {
                        out.lit(s);
                    }
                }
                Part::Sgl { text, dollar } => {
                    out.allow_empty = true;
                    out.push(part(sgl(text, *dollar), Quote::Single));
                }
                Part::Dbl(inner) => {
                    let elems = match inner.as_slice() {
                        [Part::Param(pe)] => self.quoted_elem_fields(pe, nested)?,
                        _ => None,
                    };
                    if let Some(elems) = elems {
                        out.elems(elems, |out, elem| out.push(part(elem, Quote::Double)));
                        continue;
                    }
                    out.allow_empty = true;
                    for mut p in self.word_field(inner, Quote::Double, nested)? {
                        p.quote = Quote::Double;
                        out.push(p);
                    }
                }
                Part::Param(pe) => match self.unquoted_elem_fields(pe, nested) {
                    // Each element is split on its own: joined and re-split,
                    // fields would be lost.
                    Some(elems) => {
                        out.elems(elems.unwrap_or_default(), |out, elem| out.split(&elem))
                    }
                    None => {
                        let val = self.param_exp(pe, nested)?;
                        out.split(&val);
                    }
                },
                Part::CmdSubst(stmts) | Part::ProcSubst(stmts) => nested.push(self.nested(stmts)),
                Part::Arith(a) => {
                    let n = self.arithm(a, nested)?;
                    out.push(part(n.to_string(), Quote::None));
                }
                // The extglob option is never set: Go's expander refuses.
                Part::ExtGlob(..) => return Err(Fail),
            }
        }
        Ok(out.finish())
    }

    // ---- Lists: "$@", "${a[@]}" ------------------------------------

    /// mvdan's listElems: the elements of a `*` or `@` expansion, `None`
    /// for its nil (Go tells a nil list from an empty one), with whether
    /// it is a `*` form; `None` outright for any other expansion.
    fn list_elems(
        &mut self,
        pe: &ParamExp,
        nested: &mut Vec<Script>,
    ) -> Option<(Option<Vec<String>>, bool)> {
        if matches!(pe.name.as_str(), "*" | "@") {
            return Some((self.slice_elems(pe, None, true, nested), pe.name == "*"));
        }
        let Some(Index::All { star }) = pe.index else {
            return None;
        };
        match self.var(&pe.name) {
            Var::Array(a) => {
                let elems: Vec<(i64, String)> = a.into_iter().collect();
                Some((self.slice_elems(pe, Some(elems), false, nested), star))
            }
            _ => None,
        }
    }

    fn unquoted_elem_fields(
        &mut self,
        pe: &ParamExp,
        nested: &mut Vec<Script>,
    ) -> Option<Option<Vec<String>>> {
        if pe.excl || pe.length || matches!(pe.op, Some(ParamOp::Repl { .. } | ParamOp::Exp(..))) {
            return None;
        }
        self.list_elems(pe, nested).map(|(elems, _)| elems)
    }

    /// mvdan's quotedElemFields: the fields of `"${a[@]}"` and the like,
    /// or `None` for any other expansion inside double quotes.
    fn quoted_elem_fields(
        &mut self,
        pe: &ParamExp,
        nested: &mut Vec<Script>,
    ) -> R<Option<Vec<String>>> {
        if pe.length {
            return Ok(None);
        }
        if pe.excl {
            if let (Some(Index::All { star: false }), Var::Array(a)) =
                (&pe.index, self.var(&pe.name))
            {
                return Ok(Some(a.keys().map(i64::to_string).collect()));
            }
            return Ok(None);
        }
        if let Some((elems, star)) = self.list_elems(pe, nested) {
            let elems = self.per_elem_ops(pe, elems, nested)?;
            if star {
                return Ok(Some(vec![self.ifs_join(&elems.unwrap_or_default())]));
            }
            return Ok(elems);
        }
        if matches!(pe.index, Some(Index::All { star: false })) && !self.var(&pe.name).is_set() {
            return Ok(Some(Vec::new()));
        }
        Ok(None)
    }

    /// mvdan's sliceElems: `${a[@]:offset:length}` over the elements, by
    /// index (as for a sparse array: an array's offset counts from one
    /// past its last index when negative); positional ones by position,
    /// starting at `$0`. An offset or length that fails leaves the list as
    /// it is.
    fn slice_elems(
        &mut self,
        pe: &ParamExp,
        elems: Option<Vec<(i64, String)>>,
        positional: bool,
        nested: &mut Vec<Script>,
    ) -> Option<Vec<String>> {
        let values = |elems: Vec<(i64, String)>| elems.into_iter().map(|(_, v)| v).collect();
        let Some(ParamOp::Slice(offset, length)) = &pe.op else {
            return elems.map(values);
        };
        let mut elems = elems.unwrap_or_default();
        if positional {
            elems.insert(0, (0, self.var("0").string()));
        }
        let Ok(offset) = self.arithm(offset, nested) else {
            return Some(values(elems));
        };
        let start = if positional {
            slice_pos(offset, elems.len())
        } else {
            let past = elems.last().map_or(0, |(k, _)| k.wrapping_add(1));
            let offset = match offset {
                o if o >= 0 => o,
                o if o.wrapping_add(past) >= 0 => o.wrapping_add(past),
                _ => past,
            };
            elems.partition_point(|(k, _)| *k < offset)
        };
        elems.drain(..start);
        if let Some(length) = length {
            if let Ok(n) = self.arithm(length, nested) {
                elems.truncate(slice_pos(n, elems.len()));
            }
        }
        Some(values(elems))
    }

    /// mvdan's perElemOps: pattern removal, replacement or case change
    /// applied to each element; Go's nil list stays nil only where Go
    /// leaves it untouched.
    fn per_elem_ops(
        &mut self,
        pe: &ParamExp,
        elems: Option<Vec<String>>,
        nested: &mut Vec<Script>,
    ) -> R<Option<Vec<String>>> {
        match &pe.op {
            Some(ParamOp::Repl { all, orig, with }) => {
                self.replace_elems(*all, orig, with.as_ref(), elems, nested)
            }
            Some(ParamOp::Exp(op, word)) => {
                let arg = self.literal(word, nested)?;
                Ok(match op {
                    ExpOp::RemSmallPrefix
                    | ExpOp::RemLargePrefix
                    | ExpOp::RemSmallSuffix
                    | ExpOp::RemLargeSuffix => {
                        Some(remove_pattern_elems(*op, &arg, &elems.unwrap_or_default()))
                    }
                    ExpOp::UpperFirst | ExpOp::UpperAll | ExpOp::LowerFirst | ExpOp::LowerAll => {
                        case_conv_elems(*op, &arg, elems)
                    }
                    _ => elems,
                })
            }
            _ => Ok(elems),
        }
    }

    fn replace_elems(
        &mut self,
        all: bool,
        orig: &Word,
        with: Option<&Word>,
        elems: Option<Vec<String>>,
        nested: &mut Vec<Script>,
    ) -> R<Option<Vec<String>>> {
        let orig = self.pattern(orig, nested)?;
        if orig.is_empty() {
            return Ok(elems);
        }
        let with = match with {
            Some(w) => self.literal(w, nested)?,
            None => String::new(),
        };
        let rx = pattern::regexp(&orig)
            .ok()
            .and_then(|e| pattern::compile(&e));
        let mut out = Vec::new();
        for elem in elems.unwrap_or_default() {
            let Some(rx) = &rx else {
                out.push(elem);
                continue;
            };
            let mut s = String::new();
            let mut last = 0;
            for m in rx.find_iter(&elem).take(if all { usize::MAX } else { 1 }) {
                s.push_str(&elem[last..m.start()]);
                s.push_str(&with);
                last = m.end();
            }
            s.push_str(&elem[last..]);
            out.push(capped(s)?);
        }
        Ok(Some(out))
    }

    // ---- One parameter ---------------------------------------------

    /// mvdan's paramExp: the parameter's value, then its operator.
    fn param_exp(&mut self, pe: &ParamExp, nested: &mut Vec<Script>) -> R<String> {
        let all = matches!(pe.name.as_str(), "@" | "*");
        let index = if all {
            Some(Index::All {
                star: pe.name == "*",
            })
        } else {
            pe.index.clone()
        };
        let joiner = Joiner {
            star: matches!(index, Some(Index::All { star: true })),
            ifs: self.ifs(),
        };
        let vr = self.var(&pe.name);
        let (mut slice_offset, mut slice_len) = (0, 0);
        if let Some(ParamOp::Slice(offset, length)) = &pe.op {
            slice_offset = self.arithm(offset, nested)?;
            if let Some(length) = length {
                slice_len = self.arithm(length, nested)?;
            }
        }
        let indexed_all = matches!(index, Some(Index::All { .. }));
        // An array indexed whole is its (sliced) elements; anything else
        // one value, by index.
        let (s, elems, set, by_index) = match (&vr, indexed_all) {
            (Var::Array(a), true) => {
                let list: Vec<(i64, String)> = a.clone().into_iter().collect();
                let e = self
                    .slice_elems(pe, Some(list), all, nested)
                    .unwrap_or_default();
                (joiner.join(&e), Some(e), true, false)
            }
            _ => {
                let (s, set) = self.var_ind(&vr, index.as_ref(), nested)?;
                // An unset variable indexed whole has no elements (Go's nil).
                let elems = (!(indexed_all && vr == Var::Unset)).then(|| vec![s.clone()]);
                (s, elems, set, true)
            }
        };
        if pe.length {
            let n = if indexed_all {
                elems.as_ref().map_or(0, Vec::len)
            } else {
                s.chars().count()
            };
            return Ok(n.to_string());
        }
        if pe.excl {
            return match (&pe.index, &vr) {
                (Some(_), Var::Array(a)) => {
                    Ok(a.keys().map(i64::to_string).collect::<Vec<_>>().join(" "))
                }
                _ if matches!(pe.op, Some(ParamOp::Unsupported)) => Ok(String::new()),
                (_, Var::Unset) => Err(Fail),
                _ if s.is_empty() => Ok(String::new()),
                _ => Ok(self.var(&s).string()),
            };
        }
        let s = match &pe.op {
            None => s,
            Some(ParamOp::Unsupported) => return Err(Fail),
            Some(ParamOp::Slice(_, length)) if by_index => {
                slice_chars(&s, slice_offset, length.as_ref().map(|_| slice_len))
            }
            Some(ParamOp::Slice(..)) => s,
            Some(ParamOp::Repl { all, orig, with }) => {
                let replaced = self.replace_elems(*all, orig, with.as_ref(), elems, nested)?;
                joiner.join(&replaced.unwrap_or_default())
            }
            Some(ParamOp::Exp(ExpOp::Other(letter), word)) => {
                self.literal(word, nested)?;
                self.transform(*letter, s, &vr, &pe.name)
            }
            Some(ParamOp::Exp(op, word)) => {
                let arg = self.literal(word, nested)?;
                exp_op(*op, s, set, arg, elems, &joiner)?
            }
        };
        capped(s)
    }

    /// `${x@L}` and its kin.
    fn transform(&self, letter: char, s: String, vr: &Var, name: &str) -> String {
        let flags = if matches!(vr, Var::Array(_)) { "a" } else { "" };
        match letter {
            'Q' => quote(&s),
            'E' => unescape_ansi(&s),
            'a' => flags.to_string(),
            'A' if flags.is_empty() => format!("{name}={}", quote(&s)),
            'A' => format!("declare -{flags} {name}={}", quote(&s)),
            'U' => s.to_uppercase(),
            'L' => s.to_lowercase(),
            'u' => {
                let mut chars = s.chars();
                match chars.next() {
                    Some(c) => c.to_uppercase().chain(chars).collect(),
                    None => s,
                }
            }
            _ => s,
        }
    }

    /// mvdan's varInd: the value at an index, and whether it is set.
    fn var_ind(
        &mut self,
        vr: &Var,
        index: Option<&Index>,
        nested: &mut Vec<Script>,
    ) -> R<(String, bool)> {
        let Some(index) = index else {
            return Ok(match vr {
                Var::Array(a) => match a.get(&0) {
                    Some(v) => (v.clone(), true),
                    None => (String::new(), false),
                },
                v => (v.string(), v.is_set()),
            });
        };
        match vr {
            Var::Str(s) => {
                let n = match index {
                    Index::All { .. } => 0,
                    Index::Expr(a) => self.arithm(a, nested)?,
                };
                Ok(if n == 0 {
                    (s.clone(), true)
                } else {
                    (String::new(), false)
                })
            }
            Var::Array(a) => match index {
                Index::All { .. } => Ok((a.values().cloned().collect::<Vec<_>>().join(" "), true)),
                Index::Expr(e) => {
                    let mut i = self.arithm(e, nested)?;
                    if i < 0 {
                        let max = a.keys().next_back().copied().unwrap_or(-1);
                        i = i.wrapping_add(max + 1);
                        if i < 0 {
                            return Err(Fail);
                        }
                    }
                    Ok(match a.get(&i) {
                        Some(v) => (v.clone(), true),
                        None => (String::new(), false),
                    })
                }
            },
            Var::Unset => Ok((String::new(), false)),
        }
    }

    // ---- Arithmetic --------------------------------------------------

    /// mvdan's Arithm: each operand expanded, then read as a number or as
    /// a variable's name (recursively, up to 100 names).
    pub(crate) fn arithm(&mut self, a: &Arith, nested: &mut Vec<Script>) -> R<i64> {
        let mut operand = |word: &Word| -> Result<i64, arith::Failure> {
            let mut text = self
                .literal(word, nested)
                .map_err(|Fail| arith::Failure::Eval)?;
            for _ in 0..100 {
                if !valid_name(&text) {
                    break;
                }
                let value = self.var(&text).string();
                if value.is_empty() {
                    break;
                }
                text = value;
            }
            Ok(arith::atoi(&text))
        };
        arith::eval(a, &mut operand).map_err(|_| Fail)
    }
}

/// How a list's elements are joined into one value: a `*` form by IFS's
/// first character, any other by a space.
struct Joiner {
    star: bool,
    ifs: String,
}

impl Joiner {
    fn join(&self, elems: &[String]) -> String {
        if self.star {
            let sep: String = self.ifs.chars().take(1).collect();
            elems.join(&sep)
        } else {
            elems.join(" ")
        }
    }
}

/// mvdan's slicePos: a slice bound within `len`, a negative one counted
/// from the end (and past the start, the end itself).
fn slice_pos(n: i64, len: usize) -> usize {
    let len_i = i64::try_from(len).unwrap_or(i64::MAX);
    let n = match n {
        n if n < 0 && len_i + n < 0 => len_i,
        n if n < 0 => len_i + n,
        n => n.min(len_i),
    };
    usize::try_from(n).unwrap_or(len)
}

/// `${x:offset:length}` of one value, in characters.
fn slice_chars(s: &str, offset: i64, length: Option<i64>) -> String {
    let chars: Vec<char> = s.chars().collect();
    let rest = &chars[slice_pos(offset, chars.len())..];
    let end = length.map_or(rest.len(), |n| slice_pos(n, rest.len()));
    rest[..end].iter().collect()
}

/// One of the `${x<op>word}` operators over the value `s` (whether `set`)
/// and its elements, `arg` the word expanded: the value, or a failure (an
/// error expansion, or an assignment the read-only environment refuses).
/// `${x@<letter>}` is the caller's.
fn exp_op(
    op: ExpOp,
    s: String,
    set: bool,
    arg: String,
    elems: Option<Vec<String>>,
    joiner: &Joiner,
) -> R<String> {
    Ok(match op {
        ExpOp::AlternateUnsetOrNull if s.is_empty() => s,
        ExpOp::AlternateUnsetOrNull | ExpOp::AlternateUnset if set => arg,
        ExpOp::AlternateUnsetOrNull | ExpOp::AlternateUnset => s,
        ExpOp::DefaultUnset | ExpOp::ErrorUnset | ExpOp::AssignUnset if set => s,
        ExpOp::DefaultUnset | ExpOp::DefaultUnsetOrNull if s.is_empty() => arg,
        ExpOp::ErrorUnset
        | ExpOp::ErrorUnsetOrNull
        | ExpOp::AssignUnset
        | ExpOp::AssignUnsetOrNull
            if s.is_empty() =>
        {
            return Err(Fail);
        }
        ExpOp::DefaultUnset
        | ExpOp::DefaultUnsetOrNull
        | ExpOp::ErrorUnset
        | ExpOp::ErrorUnsetOrNull
        | ExpOp::AssignUnset
        | ExpOp::AssignUnsetOrNull => s,
        ExpOp::RemSmallPrefix
        | ExpOp::RemLargePrefix
        | ExpOp::RemSmallSuffix
        | ExpOp::RemLargeSuffix => {
            joiner.join(&remove_pattern_elems(op, &arg, &elems.unwrap_or_default()))
        }
        ExpOp::UpperFirst | ExpOp::UpperAll | ExpOp::LowerFirst | ExpOp::LowerAll => {
            joiner.join(&case_conv_elems(op, &arg, elems).unwrap_or_default())
        }
        ExpOp::Other(_) => s,
    })
}

/// A single-quoted part's value: `$'...'`'s escapes decoded (mvdan's
/// Format with no arguments), cut at a NUL.
fn sgl(text: &str, dollar: bool) -> String {
    if !dollar {
        return text.to_string();
    }
    let mut s = unescape_ansi(text);
    if let Some(cut) = s.find('\0') {
        s.truncate(cut);
    }
    s
}

/// Backslashes inside double quotes (or a here-document) escape only `\`,
/// `$` and `` ` `` (and `"` inside double quotes).
fn unescape_quoted(s: &str, double: bool) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            let n = bytes[i + 1];
            if n == b'\\' || n == b'$' || n == b'`' || (double && n == b'"') {
                out.push(n);
                i += 2;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// mvdan's Format escapes (`\n`, `\x41`, `\101`, `é`, ...).
fn unescape_ansi(format: &str) -> String {
    let f = format.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(f.len());
    let mut i = 0;
    let digits = |i: usize, max: usize, hex: bool| -> usize {
        let mut j = 0;
        while j < max && i + j < f.len() {
            let c = f[i + j];
            if c.is_ascii_digit() && (hex || c < b'8') || hex && c.is_ascii_hexdigit() {
                j += 1;
            } else {
                break;
            }
        }
        j
    };
    while i < f.len() {
        let c = f[i];
        if c != b'\\' {
            out.push(c);
            i += 1;
            continue;
        }
        i += 1;
        let Some(&e) = f.get(i) else {
            out.push(b'\\');
            break;
        };
        match e {
            b'a' => out.push(0x07),
            b'b' => out.push(0x08),
            b'e' | b'E' => out.push(0x1b),
            b'f' => out.push(0x0c),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(0x0b),
            b'\\' | b'\'' | b'"' | b'?' => out.push(e),
            b'0'..=b'7' => {
                let n = digits(i, 3, false);
                let text = std::str::from_utf8(&f[i..i + n]).unwrap_or("0");
                let v = u32::from_str_radix(text, 8).unwrap_or(0xff).min(0xff);
                out.push(u8::try_from(v).unwrap_or(0xff));
                i += n;
                continue;
            }
            b'x' | b'u' | b'U' => {
                let max = match e {
                    b'u' => 4,
                    b'U' => 8,
                    _ => 2,
                };
                let n = digits(i + 1, max, true);
                if n > 0 {
                    let text = std::str::from_utf8(&f[i + 1..i + 1 + n]).unwrap_or("0");
                    let v = u32::from_str_radix(text, 16).unwrap_or(0);
                    if e == b'x' {
                        out.push(u8::try_from(v).unwrap_or(0xff));
                    } else {
                        let mut buf = [0u8; 4];
                        let ch = char::from_u32(v).unwrap_or('\u{fffd}');
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                    i += 1 + n;
                    continue;
                }
                out.push(b'\\');
                out.push(e);
            }
            _ => {
                out.push(b'\\');
                out.push(e);
            }
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// mvdan's syntax.Quote for bash, for `${x@Q}`.
fn quote(s: &str) -> String {
    if s.is_empty() {
        return "''".to_string();
    }
    let special = s.chars().any(|c| {
        matches!(
            c,
            ';' | '"'
                | '\''
                | '('
                | ')'
                | '$'
                | '|'
                | '&'
                | '>'
                | '<'
                | '`'
                | ' '
                | '\t'
                | '\r'
                | '\n'
                | '\\'
                | '#'
                | '{'
                | '~'
                | '*'
                | '?'
                | '['
                | '='
        )
    });
    let keyword = matches!(
        s,
        "!" | "[["
            | "]]"
            | "case"
            | "coproc"
            | "do"
            | "done"
            | "elif"
            | "else"
            | "esac"
            | "fi"
            | "for"
            | "function"
            | "if"
            | "in"
            | "select"
            | "then"
            | "time"
            | "until"
            | "while"
            | "{"
            | "}"
    );
    if !special && !keyword {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// mvdan's removePattern, per element: the shortest or longest prefix
/// or suffix the pattern matches whole, removed. Go finds it with
/// `^(p)`, `(p)$` or `.*(p)$`; here a shortest one is the engine's
/// earliest match (of the reversed pattern over the reversed value, for a
/// suffix), so no search needs captures and each is linear.
fn remove_pattern_elems(op: ExpOp, pat: &str, elems: &[String]) -> Vec<String> {
    let suffix = matches!(op, ExpOp::RemSmallSuffix | ExpOp::RemLargeSuffix);
    let small = matches!(op, ExpOp::RemSmallPrefix | ExpOp::RemSmallSuffix);
    let expr = if suffix && small {
        pattern::reversed(pat)
    } else {
        pattern::regexp(pat)
    };
    let rx = expr.ok().and_then(|expr| {
        pattern::compile(&if suffix && !small {
            format!("(?:{expr})$")
        } else {
            format!("^(?:{expr})")
        })
    });
    elems
        .iter()
        .map(|elem| {
            let Some(rx) = &rx else {
                return elem.clone();
            };
            match (suffix, small) {
                (false, true) => rx
                    .shortest_match(elem)
                    .map_or_else(|| elem.clone(), |end| elem[end..].to_string()),
                (false, false) => rx
                    .find(elem)
                    .map_or_else(|| elem.clone(), |m| elem[m.end()..].to_string()),
                (true, false) => rx
                    .find(elem)
                    .map_or_else(|| elem.clone(), |m| elem[..m.start()].to_string()),
                (true, true) => {
                    let back: String = elem.chars().rev().collect();
                    rx.shortest_match(&back)
                        .map_or_else(|| elem.clone(), |end| elem[..elem.len() - end].to_string())
                }
            }
        })
        .collect()
}

/// mvdan's caseConvElems: the first character, or each, that the
/// pattern matches, in the other case.
fn case_conv_elems(op: ExpOp, pat: &str, elems: Option<Vec<String>>) -> Option<Vec<String>> {
    let upper = matches!(op, ExpOp::UpperFirst | ExpOp::UpperAll);
    let all = matches!(op, ExpOp::UpperAll | ExpOp::LowerAll);
    let rx = pattern::regexp(pat)
        .ok()
        .and_then(|e| pattern::compile(&e))?;
    let elems = elems?;
    Some(
        elems
            .into_iter()
            .map(|elem| {
                let mut out = String::new();
                for (i, c) in elem.chars().enumerate() {
                    if (all || i == 0) && rx.is_match(c.encode_utf8(&mut [0u8; 4])) {
                        // Go's unicode.ToUpper/ToLower: one character.
                        let mapped = if upper {
                            c.to_uppercase().next()
                        } else {
                            c.to_lowercase().next()
                        };
                        out.push(mapped.unwrap_or(c));
                    } else {
                        out.push(c);
                    }
                }
                out
            })
            .collect(),
    )
}

#[cfg(test)]
#[path = "expand.test.rs"]
mod tests;
