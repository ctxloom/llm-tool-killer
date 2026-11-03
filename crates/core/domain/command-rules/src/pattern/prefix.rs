//! Go's option check, `Pattern.leadsWithOption`: RE2's literal prefix of
//! the compiled `^(?:p)$` starts with `-` (and the pattern is not a lone
//! `-`). RE2 records a literal prefix only for a one-pass program, one
//! that never has two ways to go on the next character, and reads it
//! after its parser has factored alternations (common leading literals of
//! consecutive alternatives, then common leading classes, then single
//! characters merged into a class). So the check is: the pattern,
//! factored as RE2's parser factors it, is one-pass; and its leading
//! literal characters, a capture group, a case-folded character or
//! anything that branches ending them, start with `-`.
//!
//! One-pass is judged as RE2's onepass compiler judges it, approximately:
//! at each alternative and each optional repetition, the characters that
//! can come next on each way on are disjoint. The pattern corpus holds
//! the approximation to Go's verdicts.

use regex_syntax::ast::{self, Ast, FlagsItemKind, GroupKind, RepetitionKind, RepetitionRange};
use regex_syntax::hir::{Class, HirKind};

/// The pattern as the check reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Empty,
    /// A character matched as itself.
    Char(u32),
    /// Any of a set of characters: a class, `.`, a case-folded character.
    Set(Ranges),
    /// An empty-width assertion.
    Look,
    Concat(Vec<Node>),
    Alt(Vec<Node>),
    Repeat {
        node: Box<Node>,
        min: u32,
        max: Option<u32>,
    },
    Capture(Box<Node>),
}

/// Inclusive code point ranges.
type Ranges = Vec<(u32, u32)>;

/// The end of the text, as a "character" that may come next.
const END: u32 = 0x11_0000;

/// Whether Go's check finds `pattern` (translated for regex, unanchored)
/// an option. The pattern's structure is read from regex-syntax's AST,
/// which keeps it as written (its HIR factors more than RE2's parser
/// does); each leaf's characters from the HIR of the leaf alone.
pub(super) fn leads_with_option(pattern: &str) -> bool {
    let Ok(ast) = ast::parse::Parser::new().parse(pattern) else {
        return false;
    };
    let node = Reader { pattern }.node(&ast, &mut Flags::default());
    if !one_pass(&node, &vec![(END, END)]) {
        return false;
    }
    let (prefix, complete) = literal_prefix(&node);
    prefix.first() == Some(&u32::from('-')) && !(complete && prefix.len() == 1)
}

/// The flags in force where a leaf is, as the leaf is read with them.
#[derive(Clone, Default)]
struct Flags {
    /// Each flag set or cleared, in order (`i`, `-s`).
    written: Vec<(char, Sign)>,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Sign {
    Set,
    Clear,
}

impl Flags {
    fn apply(&mut self, flags: &ast::Flags) {
        let mut sign = Sign::Set;
        for item in &flags.items {
            match &item.kind {
                FlagsItemKind::Negation => sign = Sign::Clear,
                FlagsItemKind::Flag(flag) => {
                    let letter = match flag {
                        ast::Flag::CaseInsensitive => 'i',
                        ast::Flag::MultiLine => 'm',
                        ast::Flag::DotMatchesNewLine => 's',
                        ast::Flag::SwapGreed => 'U',
                        ast::Flag::Unicode => 'u',
                        ast::Flag::CRLF => 'R',
                        ast::Flag::IgnoreWhitespace => 'x',
                    };
                    self.written.retain(|(l, _)| *l != letter);
                    self.written.push((letter, sign));
                }
            }
        }
    }

    /// The flags as a group writes them: `i-s`.
    fn group(&self) -> String {
        let set: String = self
            .written
            .iter()
            .filter(|(_, s)| *s == Sign::Set)
            .map(|(l, _)| *l)
            .collect();
        let clear: String = self
            .written
            .iter()
            .filter(|(_, s)| *s == Sign::Clear)
            .map(|(l, _)| *l)
            .collect();
        match clear.is_empty() {
            true => set,
            false => format!("{set}-{clear}"),
        }
    }
}

struct Reader<'p> {
    pattern: &'p str,
}

impl Reader<'_> {
    fn node(&self, ast: &Ast, flags: &mut Flags) -> Node {
        match ast {
            Ast::Empty(_) | Ast::Flags(_) => Node::Empty,
            Ast::Assertion(_) => Node::Look,
            Ast::Literal(_)
            | Ast::Dot(_)
            | Ast::ClassUnicode(_)
            | Ast::ClassPerl(_)
            | Ast::ClassBracketed(_) => self.leaf(ast.span(), flags),
            Ast::Repetition(repetition) => {
                let (min, max) = match &repetition.op.kind {
                    RepetitionKind::ZeroOrOne => (0, Some(1)),
                    RepetitionKind::ZeroOrMore => (0, None),
                    RepetitionKind::OneOrMore => (1, None),
                    RepetitionKind::Range(RepetitionRange::Exactly(n)) => (*n, Some(*n)),
                    RepetitionKind::Range(RepetitionRange::AtLeast(n)) => (*n, None),
                    RepetitionKind::Range(RepetitionRange::Bounded(m, n)) => (*m, Some(*n)),
                };
                // RE2 simplifies a repeated empty match, and anything
                // repeated no times, to an empty match.
                match self.node(&repetition.ast, &mut flags.clone()) {
                    _ if max == Some(0) => Node::Empty,
                    Node::Empty => Node::Empty,
                    node => Node::Repeat {
                        node: Box::new(node),
                        min,
                        max,
                    },
                }
            }
            Ast::Group(group) => {
                let mut inner = flags.clone();
                match &group.kind {
                    GroupKind::NonCapturing(group_flags) => {
                        inner.apply(group_flags);
                        self.node(&group.ast, &mut inner)
                    }
                    GroupKind::CaptureIndex(_) | GroupKind::CaptureName { .. } => {
                        Node::Capture(Box::new(self.node(&group.ast, &mut inner)))
                    }
                }
            }
            Ast::Concat(concat) => {
                // A flags item sets the flags for the rest of its group.
                let mut items = Vec::new();
                for item in &concat.asts {
                    match item {
                        Ast::Flags(set) => flags.apply(&set.flags),
                        item => items.push(self.node(item, flags)),
                    }
                }
                concat_of(items)
            }
            Ast::Alternation(alternation) => factor(
                alternation
                    .asts
                    .iter()
                    .map(|branch| self.node(branch, &mut flags.clone()))
                    .collect(),
            ),
        }
    }

    /// The characters one leaf (a literal, `.`, a class) matches, read as
    /// regex reads it under `flags`.
    fn leaf(&self, span: &ast::Span, flags: &Flags) -> Node {
        let text = &self.pattern[span.start.offset..span.end.offset];
        let hir = match regex_syntax::Parser::new().parse(&format!("(?{}:{text})", flags.group())) {
            Ok(hir) => hir,
            Err(_) => return Node::Set(vec![(0, END - 1)]),
        };
        match hir.kind() {
            HirKind::Literal(literal) => concat_of(
                String::from_utf8_lossy(&literal.0)
                    .chars()
                    .map(|c| Node::Char(u32::from(c)))
                    .collect(),
            ),
            HirKind::Class(Class::Unicode(class)) => Node::Set(
                class
                    .ranges()
                    .iter()
                    .map(|r| (u32::from(r.start()), u32::from(r.end())))
                    .collect(),
            ),
            // A byte class needs `(?-u)`, which RE2 refuses; anything
            // else is read as any character, which only ever fails the
            // one-pass test.
            _ => Node::Set(vec![(0, END - 1)]),
        }
    }
}

/// `items` in sequence, nested sequences flattened.
fn concat_of(items: Vec<Node>) -> Node {
    let mut flat = Vec::new();
    for item in items {
        match item {
            Node::Concat(inner) => flat.extend(inner),
            item => flat.push(item),
        }
    }
    match flat.len() {
        0 => Node::Empty,
        1 => flat.remove(0),
        _ => Node::Concat(flat),
    }
}

/// `node`'s items in sequence.
fn items(node: &Node) -> Vec<Node> {
    match node {
        Node::Concat(items) => items.clone(),
        node => vec![node.clone()],
    }
}

/// The literal characters `node` starts with.
fn leading_chars(node: &Node) -> Vec<u32> {
    items(node)
        .iter()
        .map_while(|item| match item {
            Node::Char(c) => Some(*c),
            _ => None,
        })
        .collect()
}

/// An alternation factored as regexp/syntax's parser factors one.
fn factor(branches: Vec<Node>) -> Node {
    let branches = common_runs(
        branches,
        |node| {
            let chars = leading_chars(node);
            (!chars.is_empty()).then_some(chars)
        },
        |prefix: &[u32]| prefix.iter().copied().map(Node::Char).collect(),
    );
    let branches = common_runs(
        branches,
        |node| match items(node).first() {
            Some(piece @ Node::Set(_)) => Some(vec![piece.clone()]),
            Some(
                piece @ Node::Repeat {
                    node: inner,
                    min,
                    max,
                },
            ) if Some(*min) == *max && matches!(**inner, Node::Set(_) | Node::Char(_)) => {
                Some(vec![piece.clone()])
            }
            _ => None,
        },
        |piece: &[Node]| piece.to_vec(),
    );
    let mut merged: Vec<Node> = Vec::new();
    for branch in branches {
        let single = |node: &Node| match node {
            Node::Char(c) => Some(vec![(*c, *c)]),
            Node::Set(ranges) => Some(ranges.clone()),
            _ => None,
        };
        match (merged.last().and_then(single), single(&branch)) {
            // Merged, one set: whether it holds one character or more,
            // and in what order, no verdict of the check can see.
            (Some(mut ranges), Some(more)) => {
                ranges.extend(more);
                merged.pop();
                merged.push(Node::Set(ranges));
            }
            _ if branch == Node::Empty && merged.last() == Some(&Node::Empty) => {}
            _ => merged.push(branch),
        }
    }
    match merged.len() {
        1 => merged.remove(0),
        _ => Node::Alt(merged),
    }
}

/// Consecutive `branches` sharing a leading part (`lead` gives a
/// branch's, `common` their shared part of it) factored to the part
/// followed by the alternation of what follows it in each.
fn common_runs<T: Clone + PartialEq>(
    branches: Vec<Node>,
    lead: impl Fn(&Node) -> Option<Vec<T>>,
    nodes: impl Fn(&[T]) -> Vec<Node>,
) -> Vec<Node> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < branches.len() {
        let Some(mut common) = lead(&branches[at]) else {
            out.push(branches[at].clone());
            at += 1;
            continue;
        };
        // From the branch itself, which shares all of its own.
        let mut end = at;
        while let Some(next) = branches.get(end).and_then(&lead) {
            let same = common.iter().zip(&next).take_while(|(a, b)| a == b).count();
            if same == 0 {
                break;
            }
            common.truncate(same);
            end += 1;
        }
        if end - at == 1 {
            out.push(branches[at].clone());
        } else {
            let rests: Vec<Node> = branches[at..end]
                .iter()
                .map(|branch| concat_of(items(branch)[common.len()..].to_vec()))
                .collect();
            let mut factored = nodes(&common);
            factored.push(factor(rests));
            out.push(concat_of(factored));
        }
        at = end;
    }
    out
}

fn overlaps(a: &Ranges, b: &Ranges) -> bool {
    a.iter()
        .any(|&(al, ah)| b.iter().any(|&(bl, bh)| al <= bh && bl <= ah))
}

/// The characters `node` can start with, and whether it can match empty.
fn first(node: &Node) -> (Ranges, bool) {
    match node {
        Node::Empty | Node::Look => (Vec::new(), true),
        Node::Char(c) => (vec![(*c, *c)], false),
        Node::Set(ranges) => (ranges.clone(), false),
        Node::Concat(items) => first_of(items, &Vec::new(), true),
        Node::Alt(branches) => {
            let mut ranges = Vec::new();
            let mut empty = false;
            for branch in branches {
                let (more, nullable) = first(branch);
                ranges.extend(more);
                empty |= nullable;
            }
            (ranges, empty)
        }
        Node::Repeat { node, min, .. } => {
            let (ranges, nullable) = first(node);
            (ranges, nullable || *min == 0)
        }
        Node::Capture(node) => first(node),
    }
}

/// The characters `items`, then `follow`, can start with, and whether all
/// of `items` can match empty (`at_end` adds `follow` then).
fn first_of(items: &[Node], follow: &Ranges, at_end: bool) -> (Ranges, bool) {
    let mut ranges = Vec::new();
    for item in items {
        let (more, nullable) = first(item);
        ranges.extend(more);
        if !nullable {
            return (ranges, false);
        }
    }
    if at_end {
        ranges.extend(follow.iter().copied());
    }
    (ranges, true)
}

/// Whether `node`, followed by what can start with `follow`, never has
/// two ways on at one character.
fn one_pass(node: &Node, follow: &Ranges) -> bool {
    match node {
        Node::Empty | Node::Char(_) | Node::Set(_) | Node::Look => true,
        Node::Capture(node) => one_pass(node, follow),
        Node::Concat(items) => (0..items.len()).all(|i| {
            let (next, _) = first_of(&items[i + 1..], follow, true);
            one_pass(&items[i], &next)
        }),
        Node::Alt(branches) => {
            let ways: Vec<Ranges> = branches
                .iter()
                .map(|branch| first_of(std::slice::from_ref(branch), follow, true).0)
                .collect();
            let disjoint =
                (0..ways.len()).all(|i| (i + 1..ways.len()).all(|j| !overlaps(&ways[i], &ways[j])));
            disjoint && branches.iter().all(|branch| one_pass(branch, follow))
        }
        Node::Repeat { node, min, max } => {
            let (start, nullable) = first(node);
            if *max == Some(*min) {
                let copies = vec![(**node).clone(); *min as usize];
                return one_pass(&concat_of(copies), follow);
            }
            // After a copy comes another, or what follows: one more at
            // most (`x?`) is followed only by what follows.
            let mut after = follow.clone();
            if *max != Some(1) {
                after.extend(start.iter().copied());
            }
            !nullable && !overlaps(&start, follow) && one_pass(node, &after)
        }
    }
}

/// RE2's literal prefix of `node`: its leading characters, the copies a
/// repetition must make counted out (all of them, when what is repeated
/// is all literal, else the first one's prefix); and whether that is the
/// whole pattern.
fn literal_prefix(node: &Node) -> (Vec<u32>, bool) {
    let mut prefix = Vec::new();
    for item in items(node) {
        match item {
            Node::Char(c) => prefix.push(c),
            Node::Empty if prefix.is_empty() => {}
            Node::Repeat { node, min, max } if min > 0 => {
                let (once, whole) = literal_prefix(&node);
                prefix.extend(&once);
                if !whole {
                    return (prefix, false);
                }
                for _ in 1..min {
                    prefix.extend(&once);
                }
                if max != Some(min) {
                    return (prefix, false);
                }
            }
            _ => return (prefix, false),
        }
    }
    (prefix, true)
}
