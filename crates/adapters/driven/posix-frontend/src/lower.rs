//! The lowering: Go ltk's (internal/ltk/frontend/shell/shell.go,
//! `lowerer`) over the converted tree, into the command graph.
//!
//! Words expand (`expand`) against the environment overlaid with the
//! assignments seen earlier in the script; a subshell (`( )`, `$( )`,
//! backquotes, `<( )`) inherits a copy, a brace group shares them.
//! Substitutions are captured as nested scripts and never run. Control
//! flow is flattened: a compound command is walked, as Go's syntax.Walk
//! walks it, for the calls inside.
//!
//! Where the port closes a gap Go has (plan §0), it records more than Go
//! does, and the graph's shape stays Go's:
//! - a declaration's assignments (`export X=git`) are seen by later
//!   commands;
//! - an array (`cmd=(git push)`) keeps its elements, which `${cmd[@]}`
//!   expands;
//! - a here-document body's substitutions are captured as nested scripts
//!   of the command it feeds.

use std::collections::BTreeMap;
use std::rc::Rc;

use command_graph::{Assignment, Connector, Job, Pipeline, Redirect, Script, Shell, SimpleCommand};
use guard_ports::Environment;

use crate::syntax::{Assign, Call, Cmd, DeclArg, Heredoc, Item, Join, Part, Redir, Stmt, Word};

/// A variable the script set, as the lowering keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
    Str(String),
    /// An indexed array: its elements by index (a closed gap; Go keeps
    /// none).
    Array(BTreeMap<i64, String>),
}

/// The lowering of one script and the scripts nested in it.
pub(crate) struct Lowerer<'e> {
    pub(crate) shell: Shell,
    pub(crate) env: &'e dyn Environment,
    /// The assignments seen so far in this scope.
    pub(crate) vars: BTreeMap<String, Rc<Value>>,
    /// The field separators last compiled, and the IFS they are for.
    pub(crate) separators: Option<(String, Option<regex::Regex>)>,
}

impl<'e> Lowerer<'e> {
    pub(crate) fn new(shell: Shell, env: &'e dyn Environment) -> Lowerer<'e> {
        Lowerer {
            shell,
            env,
            vars: BTreeMap::new(),
            separators: None,
        }
    }

    /// A scope of its own, inheriting this one's assignments.
    pub(crate) fn subshell(&self) -> Lowerer<'e> {
        Lowerer {
            shell: self.shell,
            env: self.env,
            vars: self.vars.clone(),
            separators: self.separators.clone(),
        }
    }

    /// `stmts` lowered into a nested script of the command whose
    /// expansion found them.
    pub(crate) fn nested(&self, stmts: &[Stmt]) -> Script {
        Script {
            shell: self.shell,
            pipelines: self.subshell().lower_stmts(stmts),
        }
    }

    pub(crate) fn lower_stmts(&mut self, stmts: &[Stmt]) -> Vec<Pipeline> {
        let mut out = Vec::new();
        for (i, st) in stmts.iter().enumerate() {
            let conn = if i == 0 {
                Connector::First
            } else {
                Connector::Sequence
            };
            out.extend(self.lower_stmt(st, conn));
        }
        out
    }

    fn lower_stmt(&mut self, st: &Stmt, conn: Connector) -> Vec<Pipeline> {
        let mut pipelines = self.lower_cmd(st, conn);
        if st.background {
            for command in pipelines.iter_mut().flat_map(|p| p.commands.iter_mut()) {
                command.job = Job::Background;
            }
        }
        pipelines
    }

    fn lower_cmd(&mut self, st: &Stmt, conn: Connector) -> Vec<Pipeline> {
        match &st.cmd {
            Cmd::None => {
                let mut sc = SimpleCommand::default();
                self.redirects(&mut sc, &st.redirs);
                vec![pipeline(conn, vec![sc])]
            }
            Cmd::Call(call) => vec![pipeline(
                conn,
                vec![self.lower_call(call, Some(&st.redirs))],
            )],
            Cmd::Chain(first, rest) => {
                let mut out = self.lower_stmt(first, conn);
                for (join, st) in rest {
                    let conn = match join {
                        Join::And => Connector::And,
                        Join::Or => Connector::Or,
                    };
                    out.extend(self.lower_stmt(st, conn));
                }
                out
            }
            Cmd::Pipe(stmts) => {
                let commands = stmts
                    .iter()
                    .flat_map(|st| {
                        self.lower_stmt(st, Connector::First)
                            .into_iter()
                            .flat_map(|p| p.commands)
                            .collect::<Vec<_>>()
                    })
                    .collect();
                vec![pipeline(conn, commands)]
            }
            Cmd::Block(stmts) => self.lower_group(stmts, conn),
            Cmd::Subshell(stmts) => self.subshell().lower_group(stmts, conn),
            Cmd::Decl(args) => {
                let mut out = Vec::new();
                for arg in args {
                    match arg {
                        DeclArg::Word(w) => self.walk_word(w, &mut out),
                        DeclArg::Assign(a) => self.walk_assign(a, &mut out),
                    }
                }
                self.declare(args);
                out
            }
            Cmd::Compound(items) => {
                let mut out = Vec::new();
                self.walk_items(items, &mut out);
                out
            }
        }
    }

    /// A `{ }` or `( )`: its statements, the first carrying the enclosing
    /// statement's connector.
    fn lower_group(&mut self, stmts: &[Stmt], conn: Connector) -> Vec<Pipeline> {
        let mut pipelines = self.lower_stmts(stmts);
        if let Some(first) = pipelines.first_mut() {
            first.connector = conn;
        }
        pipelines
    }

    pub(crate) fn lower_call(&mut self, call: &Call, redirs: Option<&[Redir]>) -> SimpleCommand {
        let mut sc = SimpleCommand::default();
        let mut nested = Vec::new();
        let mut assigned = Vec::new();
        for a in &call.assigns {
            let value = match &a.value {
                Some(w) => self.literal_or_fallback(w, &mut nested),
                None => String::new(),
            };
            let array = a
                .array
                .as_ref()
                .map(|elements| self.array(elements, &mut nested));
            sc.assignments.push(Assignment {
                name: a.name.clone(),
                value: value.clone(),
            });
            assigned.push((a, value, array));
        }
        sc.argv = match self.fields(&call.args, &mut nested) {
            Ok(argv) => argv,
            Err(_) => call
                .args
                .iter()
                .map(fallback)
                .filter(|s| !s.is_empty())
                .collect(),
        };
        sc.nested = nested;
        if let Some(redirs) = redirs {
            self.redirects(&mut sc, redirs);
        }
        // A pure assignment updates what later commands expand against.
        if call.args.is_empty() {
            for (a, value, array) in assigned {
                if !a.name.is_empty() {
                    self.assign(a, value, array);
                }
            }
        }
        sc
    }

    /// Each redirect's target, and each expanded here-document body's
    /// substitutions captured (a closed gap).
    fn redirects(&mut self, sc: &mut SimpleCommand, redirs: &[Redir]) {
        for r in redirs {
            let target = match &r.target {
                Some(w) => self.literal_or_fallback(w, &mut sc.nested),
                None => String::new(),
            };
            sc.redirects.push(Redirect {
                op: r.op.to_string(),
                target,
            });
            if let Some(Heredoc::Expanded(body)) = &r.heredoc {
                let _ = self.document(body, &mut sc.nested);
            }
        }
    }

    /// An array's elements, by index, each expanded as a word is for argv
    /// (`(a "b c")` is two elements).
    fn array(
        &mut self,
        elements: &[(Option<Word>, Word)],
        nested: &mut Vec<Script>,
    ) -> BTreeMap<i64, String> {
        let mut out = BTreeMap::new();
        let mut next: i64 = 0;
        for (index, value) in elements {
            if let Some(index) = index {
                let text = self.literal_or_fallback(index, nested);
                next = crate::arith::atoi(&text);
                let value = self.literal_or_fallback(value, nested);
                out.insert(next, value);
                next = next.wrapping_add(1);
                continue;
            }
            let fields = self
                .fields(std::slice::from_ref(value), nested)
                .unwrap_or_else(|_| {
                    let f = fallback(value);
                    if f.is_empty() {
                        Vec::new()
                    } else {
                        vec![f]
                    }
                });
            for f in fields {
                out.insert(next, f);
                next = next.wrapping_add(1);
            }
        }
        out
    }

    /// Records an assignment: Go's string (`x+=v` sets `v`, as Go does,
    /// and `x[i]=v` sets `x`), or the port's array.
    fn assign(&mut self, a: &Assign, value: String, array: Option<BTreeMap<i64, String>>) {
        let current = self.vars.get(&a.name).cloned();
        let new = match (array, current.as_deref()) {
            (Some(mut elements), Some(Value::Array(old))) if a.append => {
                let mut merged = old.clone();
                let mut next = merged.keys().next_back().map_or(0, |k| k.wrapping_add(1));
                for (_, v) in std::mem::take(&mut elements) {
                    merged.insert(next, v);
                    next = next.wrapping_add(1);
                }
                Value::Array(merged)
            }
            (Some(elements), _) => Value::Array(elements),
            (None, Some(Value::Array(old))) if a.index.is_some() => {
                let mut merged = old.clone();
                let index = a.index.as_ref().map_or(0, |w| {
                    let text = self.literal_or_fallback(w, &mut Vec::new());
                    crate::arith::atoi(&text)
                });
                merged.insert(index, value);
                Value::Array(merged)
            }
            (None, _) => Value::Str(value),
        };
        self.vars.insert(a.name.clone(), Rc::new(new));
    }

    /// A declaration's assignments recorded (a closed gap: Go walks the
    /// clause and records nothing). An associative array (`-A`) is not
    /// modelled, so its declaration records nothing, as in Go.
    fn declare(&mut self, args: &[DeclArg]) {
        let mut scratch = Vec::new();
        let associative = args.iter().any(|arg| match arg {
            DeclArg::Word(w) => {
                let flag = fallback(w);
                flag.starts_with('-') && flag.contains('A')
            }
            DeclArg::Assign(_) => false,
        });
        if associative {
            return;
        }
        for arg in args {
            let DeclArg::Assign(a) = arg else {
                continue;
            };
            let value = match &a.value {
                Some(w) => self.literal_or_fallback(w, &mut scratch),
                None => String::new(),
            };
            let array = a
                .array
                .as_ref()
                .map(|elements| self.array(elements, &mut scratch));
            if !a.name.is_empty() {
                self.assign(a, value, array);
            }
        }
    }

    // ---- The walk (Go's lowerCompound over syntax.Walk) --------------

    fn walk_items(&mut self, items: &[Item], out: &mut Vec<Pipeline>) {
        for item in items {
            match item {
                Item::Stmt(st) => self.walk_stmt(st, out),
                Item::Word(w) => self.walk_word(w, out),
                Item::Arith(a) => self.walk_arith(a, out),
            }
        }
    }

    /// The calls in a statement, each a pipeline of its own, lowered in
    /// this scope with no redirects (Go's `lowerCall(call, nil)`); the
    /// walk goes on into the statement's redirects.
    fn walk_stmt(&mut self, st: &Stmt, out: &mut Vec<Pipeline>) {
        match &st.cmd {
            Cmd::None => {}
            Cmd::Call(call) => {
                let sc = self.lower_call(call, None);
                out.push(pipeline(Connector::Sequence, vec![sc]));
            }
            Cmd::Chain(first, rest) => {
                self.walk_stmt(first, out);
                for (_, st) in rest {
                    self.walk_stmt(st, out);
                }
            }
            Cmd::Pipe(stmts) | Cmd::Block(stmts) | Cmd::Subshell(stmts) => {
                for st in stmts {
                    self.walk_stmt(st, out);
                }
            }
            Cmd::Decl(args) => {
                for arg in args {
                    match arg {
                        DeclArg::Word(w) => self.walk_word(w, out),
                        DeclArg::Assign(a) => self.walk_assign(a, out),
                    }
                }
            }
            Cmd::Compound(items) => self.walk_items(items, out),
        }
        for r in &st.redirs {
            if let Some(w) = &r.target {
                self.walk_word(w, out);
            }
            if let Some(Heredoc::Expanded(body)) = &r.heredoc {
                self.walk_word(body, out);
            }
        }
    }

    fn walk_assign(&mut self, a: &Assign, out: &mut Vec<Pipeline>) {
        if let Some(w) = &a.value {
            self.walk_word(w, out);
        }
        if let Some(w) = &a.index {
            self.walk_word(w, out);
        }
        for (index, value) in a.array.iter().flatten() {
            if let Some(index) = index {
                self.walk_word(index, out);
            }
            self.walk_word(value, out);
        }
    }

    pub(crate) fn walk_word(&mut self, word: &Word, out: &mut Vec<Pipeline>) {
        for part in word {
            match part {
                Part::Lit(_) | Part::Sgl { .. } | Part::ExtGlob(..) => {}
                Part::Dbl(inner) => self.walk_word(inner, out),
                Part::Param(pe) => {
                    if let Some(crate::syntax::Index::Expr(a)) = &pe.index {
                        self.walk_arith(a, out);
                    }
                    match &pe.op {
                        Some(crate::syntax::ParamOp::Exp(_, w)) => self.walk_word(w, out),
                        Some(crate::syntax::ParamOp::Slice(offset, length)) => {
                            self.walk_arith(offset, out);
                            if let Some(length) = length {
                                self.walk_arith(length, out);
                            }
                        }
                        Some(crate::syntax::ParamOp::Repl { orig, with, .. }) => {
                            self.walk_word(orig, out);
                            if let Some(with) = with {
                                self.walk_word(with, out);
                            }
                        }
                        Some(crate::syntax::ParamOp::Unsupported) | None => {}
                    }
                }
                Part::CmdSubst(stmts) | Part::ProcSubst(stmts) => {
                    for st in stmts {
                        self.walk_stmt(st, out);
                    }
                }
                Part::Arith(a) => self.walk_arith(a, out),
            }
        }
    }

    fn walk_arith(&mut self, arith: &crate::syntax::Arith, out: &mut Vec<Pipeline>) {
        for tok in &arith.0 {
            if let crate::syntax::ArithTok::Operand(w) = tok {
                self.walk_word(w, out);
            }
        }
    }
}

fn pipeline(connector: Connector, commands: Vec<SimpleCommand>) -> Pipeline {
    Pipeline {
        connector,
        commands,
    }
}

/// Go's literalFallback: a word's literal parts, double quotes' included;
/// anything that needs expanding contributes nothing.
pub(crate) fn fallback(word: &Word) -> String {
    let mut out = String::new();
    // Each level of double quotes is a frame, not a recursion.
    let mut pending: Vec<std::slice::Iter<'_, Part>> = vec![word.iter()];
    while let Some(parts) = pending.last_mut() {
        let Some(part) = parts.next() else {
            pending.pop();
            continue;
        };
        match part {
            Part::Lit(s) => out.push_str(s),
            Part::Sgl { text, .. } => out.push_str(text),
            Part::Dbl(inner) => pending.push(inner.iter()),
            _ => {}
        }
    }
    out
}
