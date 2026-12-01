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
//! Read through the generations ([`crate::generations`]): a file of an older
//! generation is decoded as that generation's type, whose shapes are
//! accepted, and migrated in memory to the current one, so a removed shape
//! is no problem but a migration (the answer says the generation it was
//! written as); only what no step can say is refused. Agrees with
//! [`crate::load`]: the document is valid here exactly when `load` reads it,
//! and then the config is the same.

use command_rules::document::Document;
use command_rules::{At, Config, ConfigError, List, Problem, Removed};
use guard_ports::config::{Edit, Generation, Inspected, Located, Span, Spans};
use serde_json::{Map, Value};

use crate::error::UnknownKey;
use crate::generations::{registry, Gen0, Gen1};
use crate::load::LoadProblem;
use crate::marked::{self, Lines, Mark, Node, Shape};
use crate::{migration_problem, CURRENT, OLDEST, STAMP};

const ROOT_KEYS: &[&str] = &[STAMP, "defaults", "rules", "path_rules"];
const DEFAULTS_KEYS: &[&str] = &[
    "shell",
    "on_parse_error",
    "repeat_window_seconds",
    "repeat_delay_seconds",
    "log_denials",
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
    let mut found = Found::new(text);
    let tree = match tree_of(text) {
        Ok(tree) => tree,
        Err(problem) => {
            found.push_load(problem.0, problem.1);
            return found.finish(None, None, None, Spans::default());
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
        return found.finish(None, None, None, Spans::default());
    };
    let (schema_version, stamped) = found.stamp(plain, &root);
    let Some(generation) = stamped else {
        let spans = spans_of(&root, &Lines::of(text), 0);
        return found.finish(None, schema_version, None, spans);
    };
    let spans = spans_of(&root, &Lines::of(text), generation);
    let structural = found.structure(plain, &root, generation);
    let mut config = None;
    if !structural {
        match decode_and_migrate(text, generation) {
            Err((problem, at)) => found.push_decode(problem, at, &root, plain, generation),
            Ok(document) => {
                let maps = Maps::of(&root, generation);
                for error in Config::problems(&document) {
                    found.push_config(error, &root, &maps);
                }
                config = Config::from_document(document).ok();
            }
        }
    }
    let generation = Generation {
        found: generation,
        current: CURRENT,
    };
    found.finish(Some(generation), schema_version, config, spans)
}

/// `text`, of `generation`, decoded as that generation's type and migrated
/// to the current document.
fn decode_and_migrate(text: &str, generation: u32) -> Result<Document, (LoadProblem, (u32, u32))> {
    let refused = |e: serde_saphyr::Error| {
        let at = e
            .location()
            .map_or((1, 1), |l| (clamp(l.line()), clamp(l.column())));
        // The reader's account is its first line; the rest is the source it
        // draws again.
        let detail = e.to_string();
        let first = detail.lines().next().unwrap_or_default().to_string();
        let report = coded_diagnostic::Report::new(coded_diagnostic::code!("decode"))
            .arg("ext_err_txt", first);
        (LoadProblem::Decode(report), at)
    };
    let registry = registry();
    let migrated = match generation {
        0 => {
            let old =
                serde_saphyr::from_str_with_options::<Option<Gen0>>(text, crate::reader_options())
                    .map_err(refused)?
                    .unwrap_or_default();
            registry.migrate_from(old, 0)
        }
        1 => {
            let old =
                serde_saphyr::from_str_with_options::<Option<Gen1>>(text, crate::reader_options())
                    .map_err(refused)?
                    .unwrap_or_default();
            registry.migrate_from(old, 1)
        }
        _ => {
            let document = serde_saphyr::from_str_with_options::<Option<Document>>(
                text,
                crate::reader_options(),
            )
            .map_err(refused)?
            .unwrap_or_default();
            registry.migrate_from(document, generation)
        }
    };
    migrated
        .map(|m| m.object)
        .map_err(|cause| (migration_problem(cause), (1, 1)))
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
    let value = serde_saphyr::from_str_with_options::<Option<Value>>(text, crate::reader_options())
        .map_err(refused)?
        .unwrap_or_else(|| Value::Object(Map::new()));
    let node = marked::parse(text).map_err(refused)?;
    Ok(Tree { value, node })
}

struct Found {
    problems: Vec<Located>,
    lines: Lines,
}

impl Found {
    fn new(text: &str) -> Found {
        Found {
            problems: Vec::new(),
            lines: Lines::of(text),
        }
    }

    /// `replacement` over the scalar `mark` is: the span the reader gave it,
    /// less the white space it runs on into.
    fn replace_scalar(&self, mark: Mark, replacement: String) -> Edit {
        let (_, end) = self.lines.trimmed(mark.from, mark.to);
        let (end_line, end_column) = self.lines.position(end);
        Edit {
            line: mark.line,
            column: mark.column,
            end_line,
            end_column,
            text: replacement,
        }
    }

    /// The scalar at `mark` as written, its quotes left off.
    fn scalar_text(&self, mark: Mark) -> String {
        let (text, _) = self.lines.trimmed(mark.from, mark.to);
        let unquoted = |q: char| text.strip_prefix(q).and_then(|t| t.strip_suffix(q));
        unquoted('"')
            .or_else(|| unquoted('\''))
            .map_or(text.clone(), str::to_string)
    }

    /// The fix of `error`, over the value at `mark`, where it is mechanical.
    fn edit_of(&self, error: &ConfigError, mark: Mark) -> Option<Edit> {
        let lowered = |value: &str, allowed: &[&str]| {
            let lower = value.to_lowercase();
            (lower != value && allowed.contains(&lower.as_str())).then_some(lower)
        };
        let text = match &error.problem {
            Problem::InvalidAction { value } => lowered(value, &["allow", "deny"]),
            Problem::InvalidMode { value } => lowered(value, &["enable", "confirm", "disable"]),
            Problem::InvalidAlignment { value } => {
                lowered(value, &["subsequence", "prefix", "exact"])
            }
            Problem::InvalidShell { value } => {
                lowered(value, &["sh", "bash", "zsh", "mksh", "pwsh", "cmd"])
            }
            // Decimal, with no leading zero.
            Problem::NotAnInteger { text } => {
                let (sign, digits) = text
                    .strip_prefix('-')
                    .map_or(("", text.as_str()), |d| ("-", d));
                let stripped = digits.trim_start_matches('0');
                (digits.len() > 1
                    && digits.starts_with('0')
                    && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| format!("{sign}{}", if stripped.is_empty() { "0" } else { stripped }))
            }
            // A deny's alignment is the one that suits it.
            Problem::AlignmentForAction { action, .. } if action == "deny" => {
                Some("subsequence".to_string())
            }
            Problem::Removed(Removed::ScalarCommand) => {
                let written = self.scalar_text(mark);
                let words: Vec<String> = written.split_whitespace().map(flow_word).collect();
                (!words.is_empty()).then(|| format!("[{}]", words.join(", ")))
            }
            _ => None,
        }?;
        Some(self.replace_scalar(mark, text))
    }

    fn push_load(&mut self, problem: LoadProblem, (line, column): (u32, u32)) {
        self.problems.push(Located {
            diagnostic: Box::new(problem),
            rule_id: None,
            path: String::new(),
            line,
            column,
            edit: None,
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
        _generation: u32,
    ) {
        let path = path_at(root, at, String::new()).unwrap_or_default();
        let rule_id = rule_id_of(&path, plain);
        self.problems.push(Located {
            diagnostic: Box::new(problem),
            rule_id,
            path,
            line: at.0,
            column: at.1,
            edit: None,
        });
    }

    fn push_config(&mut self, error: ConfigError, root: &Node, maps: &Maps) {
        let (path, segments, rule_id) = match &error.at {
            At::Rule {
                list,
                index,
                id,
                field,
            } => {
                let (file_list, file_index) = maps.in_file(*list, *index);
                let mut segments = vec![
                    Seg::Key(file_list.key().to_string()),
                    Seg::Index(file_index),
                ];
                segments.extend(field_segments(field));
                (
                    format!("{}[{file_index}].{field}", file_list.key()),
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
        let edit = self.edit_of(&error, mark);
        self.problems.push(Located {
            diagnostic: Box::new(error),
            rule_id,
            path,
            line: mark.line,
            column: mark.column,
            edit,
        });
    }

    fn push_unknown(&mut self, key: &str, path: String, mark: Mark, expected: &[&str], id: &str) {
        // A key one or two letters off one that belongs there is a typo.
        let typo = expected
            .iter()
            .map(|known| (distance(key, known), *known))
            .filter(|(d, known)| *d <= 2 && *d * 3 <= known.len() && key.len() > 3)
            .min()
            .map(|(_, known)| known);
        let edit = typo.map(|known| Edit {
            line: mark.line,
            column: mark.column,
            end_line: mark.line,
            end_column: mark.column + u32::try_from(key.chars().count()).unwrap_or(0),
            text: known.to_string(),
        });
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
            edit,
        });
    }

    /// The stamp judged at the line it is written on: what it says (none
    /// when unstamped), and the generation the file is read as, none when
    /// the stamp cannot be read (no integer, or a generation no step
    /// reads).
    fn stamp(&mut self, plain: &Map<String, Value>, root: &Node) -> (Option<u32>, Option<u32>) {
        let written = match plain.get(STAMP) {
            None => Ok(None),
            Some(value) => value
                .as_u64()
                .or_else(|| value.as_str()?.parse().ok())
                .and_then(|n| u32::try_from(n).ok())
                .map(Some)
                .ok_or_else(|| LoadProblem::BadVersion {
                    key: STAMP.to_string(),
                    text: match value {
                        Value::Null => String::new(),
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    },
                }),
        };
        let judged = written.and_then(|written| {
            let generation = written.unwrap_or(OLDEST);
            registry()
                .readable(generation)
                .map(|()| (written, generation))
                .map_err(migration_problem)
        });
        match judged {
            Ok((written, generation)) => (written, Some(generation)),
            Err(problem) => {
                let mark = root.get(STAMP).map_or(root.mark, |entry| entry.value.mark);
                self.problems.push(Located {
                    diagnostic: Box::new(problem),
                    rule_id: None,
                    path: STAMP.to_string(),
                    line: mark.line,
                    column: mark.column,
                    edit: None,
                });
                (None, None)
            }
        }
    }

    /// Unknown keys and removed forms, all of them; whether there were any.
    fn structure(&mut self, plain: &Map<String, Value>, root: &Node, generation: u32) -> bool {
        let before = self.problems.len();
        let Shape::Map(entries) = &root.shape else {
            return false;
        };
        // The extension's `version` is a generation 0 key.
        let root_keys: Vec<&str> = ROOT_KEYS
            .iter()
            .copied()
            .chain((generation == OLDEST).then_some("version"))
            .collect();
        for entry in entries {
            if !root_keys.contains(&entry.key.as_str()) {
                self.push_unknown(
                    &entry.key,
                    entry.key.clone(),
                    entry.key_mark,
                    &root_keys,
                    "",
                );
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
                self.rule_structure(list, index, id, rule, generation);
            }
        }
        self.problems.len() > before
    }

    fn rule_structure(&mut self, list: List, index: usize, id: &str, rule: &Node, generation: u32) {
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
        // Before generation 2 the removed shapes are read, and migrated.
        let old = generation < CURRENT;
        let known: Vec<&str> = match list {
            List::Rules if old => COMMAND_MATCH_KEYS
                .iter()
                .copied()
                .chain(["min_operands", "unless_arg_contains", "path"])
                .collect(),
            List::Rules => COMMAND_MATCH_KEYS.to_vec(),
            List::PathRules => PATH_MATCH_KEYS.to_vec(),
        };
        for key in keys {
            let removed = match (list, key.key.as_str(), &key.value.shape) {
                _ if old => None,
                (List::Rules, "unless_arg_contains", _) => Some(Removed::UnlessArgContains),
                (List::Rules, "min_operands", _) => Some(Removed::MinOperands),
                (List::Rules, "path", _) => Some(Removed::MatchPath),
                (List::Rules, "command", Shape::Scalar) => Some(Removed::ScalarCommand),
                _ => None,
            };
            let field = format!("match.{}", key.key);
            match removed {
                Some(removed) => {
                    let error = ConfigError {
                        at: At::Rule {
                            list,
                            index,
                            id: id.to_string(),
                            field: field.clone(),
                        },
                        problem: Problem::Removed(removed),
                    };
                    let edit = self.edit_of(&error, key.value.mark);
                    self.problems.push(Located {
                        diagnostic: Box::new(error),
                        rule_id: (!id.is_empty()).then(|| id.to_string()),
                        path: at(&field),
                        line: key.key_mark.line,
                        column: key.key_mark.column,
                        edit,
                    });
                }
                None if !known.contains(&key.key.as_str()) => {
                    self.push_unknown(&key.key, at(&field), key.key_mark, &known, id);
                }
                None => {}
            }
        }
    }

    fn finish(
        mut self,
        generation: Option<Generation>,
        schema_version: Option<u32>,
        config: Option<Config>,
        spans: Spans,
    ) -> Inspected {
        // The marks count characters; the answers count UTF-16 code units.
        for problem in &mut self.problems {
            problem.column = self.lines.utf16_column(problem.line, problem.column);
            if let Some(edit) = &mut problem.edit {
                edit.column = self.lines.utf16_column(edit.line, edit.column);
                edit.end_column = self.lines.utf16_column(edit.end_line, edit.end_column);
            }
        }
        self.problems.sort_by_key(|p| (p.line, p.column));
        let config = if self.problems.is_empty() {
            config
        } else {
            None
        };
        Inspected {
            generation,
            schema_version,
            config,
            spans,
            problems: self.problems,
        }
    }
}

/// Where each rule starts and ends, as the rules of the migrated config
/// stand: before generation 2, a command rule that only names `path` is a
/// path rule, after the file's own.
fn spans_of(root: &Node, lines: &Lines, generation: u32) -> Spans {
    let span = |rule: &Node| {
        let start_line = rule.mark.line;
        let end_line = lines.last_line_before(rule.end()).max(start_line);
        Span {
            start_line,
            end_line,
        }
    };
    let maps = Maps::of(root, generation);
    let items = |key: &str| -> Vec<&Node> {
        root.get(key)
            .map(|e| e.value.items().iter().collect())
            .unwrap_or_default()
    };
    let (rules, path_rules) = (items("rules"), items("path_rules"));
    Spans {
        rules: maps
            .rules
            .iter()
            .filter_map(|i| rules.get(*i))
            .map(|n| span(n))
            .collect(),
        path_rules: path_rules
            .iter()
            .copied()
            .chain(maps.moved.iter().filter_map(|i| rules.get(*i).copied()))
            .map(span)
            .collect(),
    }
}

/// Where the rules of the migrated config are in the file.
struct Maps {
    /// The file index of each command rule that stays one.
    rules: Vec<usize>,
    /// The file index of each command rule that became a path rule, in
    /// order; they follow the file's own path rules.
    moved: Vec<usize>,
    /// How many path rules the file has of its own.
    own_path_rules: usize,
}

impl Maps {
    fn of(root: &Node, generation: u32) -> Maps {
        let rules = root
            .get("rules")
            .map(|e| e.value.items())
            .unwrap_or_default();
        let own_path_rules = root.get("path_rules").map_or(0, |e| e.value.items().len());
        // Generation 2 is as written.
        let paths_alone = |rule: &Node| {
            generation < CURRENT
                && match rule.get("match").map(|m| &m.value.shape) {
                    Some(Shape::Map(keys)) => {
                        !keys.is_empty() && keys.iter().all(|k| k.key == "path")
                    }
                    _ => false,
                }
        };
        let (moved, stays): (Vec<usize>, Vec<usize>) =
            (0..rules.len()).partition(|i| paths_alone(&rules[*i]));
        Maps {
            rules: stays,
            moved,
            own_path_rules,
        }
    }

    /// Where the rule `index` of `list` of the migrated config is written.
    fn in_file(&self, list: List, index: usize) -> (List, usize) {
        match list {
            List::Rules => (List::Rules, self.rules.get(index).copied().unwrap_or(index)),
            List::PathRules if index < self.own_path_rules => (List::PathRules, index),
            List::PathRules => match self.moved.get(index - self.own_path_rules) {
                Some(file) => (List::Rules, *file),
                None => (List::PathRules, index),
            },
        }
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

/// A word of a flow list as the 1 to 2 step writes it: matched literally, so
/// escaped as a regular expression, and quoted when YAML would read it as
/// something else.
fn flow_word(word: &str) -> String {
    let escaped = regex::escape(word);
    let plain = escaped
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '/' | '.'))
        && !escaped.starts_with(['-', '.']);
    if plain {
        escaped
    } else {
        format!("'{}'", escaped.replace('\'', "''"))
    }
}

/// The edit distance between two keys.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(ca != *cb));
            diagonal = above;
        }
    }
    row[b.len()]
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
