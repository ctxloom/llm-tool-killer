//! A config's text inspected: every problem it holds with its place, the
//! lines each rule occupies, and what it validates to.
//!
//! The problems come in the order the file reads them. The stamp, the
//! unknown keys and the removed forms are found on the YAML tree, all of
//! them; a document that decodes then has every semantic problem listed
//! ([`Config::problems`]). A document with an unknown or removed key does
//! not decode, so its semantic problems wait until those are mended: the
//! one decode would stop at the first of them anyway.
//!
//! Agrees with [`crate::parse`]: the document is valid here exactly when
//! `parse` reads it, and then the config is the same.

use command_rules::document::Document;
use command_rules::{At, Config, ConfigError, List, Problem, Removed};
use guard_ports::config::{Inspected, Located, Span, Spans};
use serde_json::{Map, Value};

use crate::error::UnknownKey;
use crate::load::LoadProblem;
use crate::marked::{self, Lines, Mark, Node, Shape};
use crate::{check_stamp, STAMP};

const ROOT_KEYS: &[&str] = &[STAMP, "defaults", "rules", "path_rules"];
const DEFAULTS_KEYS: &[&str] = &[
    "shell",
    "on_parse_error",
    "repeat_window_seconds",
    "repeat_delay_seconds",
];
const RULE_KEYS: &[&str] = &[
    "id",
    "action",
    "message",
    "suggest",
    "mode",
    "window_seconds",
    "delay_seconds",
    "match",
];
const COMMAND_MATCH_KEYS: &[&str] = &[
    "command",
    "align",
    "args_any",
    "args_all",
    "unless",
    "backgrounded",
    "shells",
];
const PATH_MATCH_KEYS: &[&str] = &["path"];

/// `text` inspected.
pub fn inspect(text: &str) -> Inspected {
    let mut found = Found::default();
    let tree = match tree_of(text) {
        Ok(tree) => tree,
        Err(problem) => {
            found.push_load(problem.0, problem.1);
            return found.finish(None, None, Spans::default());
        }
    };
    let root = tree.node.unwrap_or(Node {
        mark: Mark {
            line: 1,
            column: 1,
            from: 0,
            to: 0,
        },
        shape: Shape::Map(Vec::new()),
    });
    let Value::Object(plain) = &tree.value else {
        found.push_load(LoadProblem::NotAMapping, (root.mark.line, root.mark.column));
        return found.finish(None, None, Spans::default());
    };
    let (schema_version, stamp_unreadable) = found.stamp(plain, &root);
    let spans = spans_of(&root, &Lines::of(text));
    let structural = found.structure(plain, &root) || stamp_unreadable;
    let mut config = None;
    if !structural {
        match serde_saphyr::from_str::<Option<Document>>(text) {
            Err(e) => {
                let at = e
                    .location()
                    .map_or((1, 1), |l| (clamp(l.line()), clamp(l.column())));
                // The reader's account is its first line; the rest is the
                // source it draws again.
                let detail = e.to_string();
                let first = detail.lines().next().unwrap_or_default();
                let report = coded_diagnostic::Report::new(coded_diagnostic::code!("decode"))
                    .arg("ext_err_txt", first);
                found.push_decode(LoadProblem::Decode(report), at, &root, plain);
            }
            Ok(document) => {
                let document = document.unwrap_or_default();
                for error in Config::problems(&document) {
                    found.push_config(error, &root);
                }
                config = Config::from_document(document).ok();
            }
        }
    }
    found.finish(schema_version, config, spans)
}

fn clamp(n: u64) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The plain tree (values) and the marked one (places), read once each.
struct Tree {
    value: Value,
    node: Option<Node>,
}

/// The two trees of `text`, or the reader's refusal and where it is.
fn tree_of(text: &str) -> Result<Tree, (LoadProblem, (u32, u32))> {
    let refused = |e: serde_saphyr::Error| {
        let at = e
            .location()
            .map_or((1, 1), |l| (clamp(l.line()), clamp(l.column())));
        (
            LoadProblem::Yaml {
                detail: e.to_string(),
            },
            at,
        )
    };
    let value = serde_saphyr::from_str::<Option<Value>>(text)
        .map_err(refused)?
        .unwrap_or_else(|| Value::Object(Map::new()));
    let node = marked::parse(text).map_err(refused)?;
    Ok(Tree { value, node })
}

#[derive(Default)]
struct Found {
    problems: Vec<Located>,
}

impl Found {
    fn push_load(&mut self, problem: LoadProblem, (line, column): (u32, u32)) {
        self.problems.push(Located {
            diagnostic: Box::new(problem),
            rule_id: None,
            path: String::new(),
            line,
            column,
        });
    }

    /// A decode problem, placed by what is at the line and column the
    /// reader named: its document path, and its rule's id.
    fn push_decode(
        &mut self,
        problem: LoadProblem,
        at: (u32, u32),
        root: &Node,
        plain: &Map<String, Value>,
    ) {
        let path = path_at(root, at, String::new()).unwrap_or_default();
        let rule_id = rule_id_of(&path, plain);
        self.problems.push(Located {
            diagnostic: Box::new(problem),
            rule_id,
            path,
            line: at.0,
            column: at.1,
        });
    }

    fn push_config(&mut self, error: ConfigError, root: &Node) {
        let (path, segments, rule_id) = match &error.at {
            At::Rule {
                list,
                index,
                id,
                field,
            } => {
                let mut segments = vec![Seg::Key(list.key().to_string()), Seg::Index(*index)];
                segments.extend(field_segments(field));
                (
                    format!("{}[{index}].{field}", list.key()),
                    segments,
                    (!id.is_empty()).then(|| id.clone()),
                )
            }
            At::Defaults { field } => (
                format!("defaults.{field}"),
                vec![
                    Seg::Key("defaults".to_string()),
                    Seg::Key(field.to_string()),
                ],
                None,
            ),
        };
        let mark = place(root, &segments);
        self.problems.push(Located {
            diagnostic: Box::new(error),
            rule_id,
            path,
            line: mark.line,
            column: mark.column,
        });
    }

    fn push_unknown(&mut self, key: &str, path: String, mark: Mark, expected: &[&str], id: &str) {
        self.problems.push(Located {
            diagnostic: Box::new(UnknownKey {
                key: key.to_string(),
                at: path.clone(),
                expected: expected.iter().map(|k| k.to_string()).collect(),
            }),
            rule_id: (!id.is_empty()).then(|| id.to_string()),
            path,
            line: mark.line,
            column: mark.column,
        });
    }

    /// The stamp judged at the line it is written on: what it says, when it
    /// is acceptable, and whether it is no integer (so the document will
    /// not decode either).
    fn stamp(&mut self, plain: &Map<String, Value>, root: &Node) -> (Option<u32>, bool) {
        match check_stamp(plain) {
            Ok(()) => (
                plain
                    .get(STAMP)
                    .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
                    .and_then(|n| u32::try_from(n).ok()),
                false,
            ),
            Err(problem) => {
                let unreadable = matches!(problem, LoadProblem::BadVersion { .. });
                let mark = root.get(STAMP).map_or(root.mark, |entry| entry.value.mark);
                self.problems.push(Located {
                    diagnostic: Box::new(problem),
                    rule_id: None,
                    path: STAMP.to_string(),
                    line: mark.line,
                    column: mark.column,
                });
                (None, unreadable)
            }
        }
    }

    /// Unknown keys and removed forms, all of them; whether there were any.
    fn structure(&mut self, plain: &Map<String, Value>, root: &Node) -> bool {
        let before = self.problems.len();
        let Shape::Map(entries) = &root.shape else {
            return false;
        };
        for entry in entries {
            if !ROOT_KEYS.contains(&entry.key.as_str()) {
                self.push_unknown(&entry.key, entry.key.clone(), entry.key_mark, ROOT_KEYS, "");
            }
        }
        if let Some(defaults) = root.get("defaults") {
            if let Shape::Map(keys) = &defaults.value.shape {
                for key in keys {
                    if !DEFAULTS_KEYS.contains(&key.key.as_str()) {
                        let path = format!("defaults.{}", key.key);
                        self.push_unknown(&key.key, path, key.key_mark, DEFAULTS_KEYS, "");
                    }
                }
            }
        }
        for list in [List::Rules, List::PathRules] {
            let Some(entry) = root.get(list.key()) else {
                continue;
            };
            let documents = plain.get(list.key()).and_then(Value::as_array);
            for (index, rule) in entry.value.items().iter().enumerate() {
                let id = documents
                    .and_then(|d| d.get(index))
                    .and_then(|r| r.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                self.rule_structure(list, index, id, rule);
            }
        }
        self.problems.len() > before
    }

    fn rule_structure(&mut self, list: List, index: usize, id: &str, rule: &Node) {
        let Shape::Map(keys) = &rule.shape else {
            return;
        };
        let at = |field: &str| format!("{}[{index}].{field}", list.key());
        for key in keys {
            if !RULE_KEYS.contains(&key.key.as_str()) {
                self.push_unknown(&key.key, at(&key.key), key.key_mark, RULE_KEYS, id);
            }
        }
        let Some(matching) = rule.get("match") else {
            return;
        };
        let Shape::Map(keys) = &matching.value.shape else {
            return;
        };
        let known = match list {
            List::Rules => COMMAND_MATCH_KEYS,
            List::PathRules => PATH_MATCH_KEYS,
        };
        for key in keys {
            let removed = match (list, key.key.as_str(), &key.value.shape) {
                (List::Rules, "unless_arg_contains", _) => Some(Removed::UnlessArgContains),
                (List::Rules, "min_operands", _) => Some(Removed::MinOperands),
                (List::Rules, "path", _) => Some(Removed::MatchPath),
                (List::Rules, "command", Shape::Scalar) => Some(Removed::ScalarCommand),
                _ => None,
            };
            let field = format!("match.{}", key.key);
            match removed {
                Some(removed) => self.problems.push(Located {
                    diagnostic: Box::new(ConfigError {
                        at: At::Rule {
                            list,
                            index,
                            id: id.to_string(),
                            field: field.clone(),
                        },
                        problem: Problem::Removed(removed),
                    }),
                    rule_id: (!id.is_empty()).then(|| id.to_string()),
                    path: at(&field),
                    line: key.key_mark.line,
                    column: key.key_mark.column,
                }),
                None if !known.contains(&key.key.as_str()) => {
                    self.push_unknown(&key.key, at(&field), key.key_mark, known, id);
                }
                None => {}
            }
        }
    }

    fn finish(
        mut self,
        schema_version: Option<u32>,
        config: Option<Config>,
        spans: Spans,
    ) -> Inspected {
        self.problems.sort_by_key(|p| (p.line, p.column));
        let config = if self.problems.is_empty() {
            config
        } else {
            None
        };
        Inspected {
            schema_version,
            config,
            spans,
            problems: self.problems,
        }
    }
}

/// Where each rule starts and ends.
fn spans_of(root: &Node, lines: &Lines) -> Spans {
    let of = |key: &str| -> Vec<Span> {
        root.get(key)
            .map(|entry| {
                entry
                    .value
                    .items()
                    .iter()
                    .map(|rule| {
                        let start_line = rule.mark.line;
                        let end_line = lines.last_line_before(rule.end()).max(start_line);
                        Span {
                            start_line,
                            end_line,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Spans {
        rules: of("rules"),
        path_rules: of("path_rules"),
    }
}

/// The document path of the node at `at` (line, column), found below
/// `node`, whose own path is `prefix`.
fn path_at(node: &Node, at: (u32, u32), prefix: String) -> Option<String> {
    let found = |n: &Node| (n.mark.line, n.mark.column) == at;
    match &node.shape {
        Shape::Scalar => None,
        Shape::Map(entries) => entries.iter().find_map(|entry| {
            let path = if prefix.is_empty() {
                entry.key.clone()
            } else {
                format!("{prefix}.{}", entry.key)
            };
            if found(&entry.value) {
                Some(path)
            } else {
                path_at(&entry.value, at, path)
            }
        }),
        Shape::Seq(items) => items.iter().enumerate().find_map(|(i, item)| {
            let path = format!("{prefix}[{i}]");
            if found(item) {
                Some(path)
            } else {
                path_at(item, at, path)
            }
        }),
    }
}

/// The id of the rule a document path (`rules[1].match.path`) is in.
fn rule_id_of(path: &str, plain: &Map<String, Value>) -> Option<String> {
    let (list, rest) = path.split_once('[')?;
    let (index, _) = rest.split_once(']')?;
    let rule = plain
        .get(list)?
        .as_array()?
        .get(index.parse::<usize>().ok()?)?;
    rule.get("id")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// A step down the tree.
#[derive(Clone, Debug)]
enum Seg {
    Key(String),
    Index(usize),
}

/// A rule's field (`match.command[2]`) as steps.
fn field_segments(field: &str) -> Vec<Seg> {
    let mut segments = Vec::new();
    for part in field.split('.') {
        let (name, mut rest) = part.split_once('[').map_or((part, ""), |(n, r)| (n, r));
        segments.push(Seg::Key(name.to_string()));
        while let Some((digits, after)) = rest.split_once(']') {
            if let Ok(i) = digits.parse() {
                segments.push(Seg::Index(i));
            }
            rest = after.strip_prefix('[').unwrap_or(after);
        }
    }
    segments
}

/// Where `segments` lead from `root`: the value there, or the nearest
/// node the file has on the way when it stops short.
fn place(root: &Node, segments: &[Seg]) -> Mark {
    let mut node = root;
    for segment in segments {
        let next = match segment {
            Seg::Key(key) => node.get(key).map(|entry| &entry.value),
            Seg::Index(i) => node.items().get(*i),
        };
        match next {
            Some(next) => node = next,
            None => break,
        }
    }
    node.mark
}

#[cfg(test)]
#[path = "inspect.test.rs"]
mod tests;
