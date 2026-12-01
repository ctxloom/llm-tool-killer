//! What the tests lower command lines with, and read Go's answers back as.

use std::collections::BTreeMap;

use command_graph::{Script, Shell};
use guard_ports::{Environment, Frontend, ParseFailure};
use serde_json::{json, Value};

use crate::PosixFrontend;

/// A fixed environment: the variables and the users' homes it was made
/// with, and nothing else.
#[derive(Clone, Debug, Default)]
pub(crate) struct Env {
    pub(crate) vars: BTreeMap<String, String>,
    pub(crate) homes: BTreeMap<String, String>,
    /// A variable whose lookup panics: a fault inside the lowering.
    pub(crate) faulty: Option<String>,
}

impl Env {
    /// The environment Go's fixtures were recorded under (the spike's,
    /// spike/oracle; scripts/go-posix/lowering_dump_test.go).
    pub(crate) fn fixture() -> Env {
        let mut env = Env::default()
            .with("HOME", "/home/u")
            .with("SUBCMD", "test")
            .with("LTK_TEST_PROGRAM", "git")
            .with("PATH", "/usr/bin");
        env.homes.insert("root".to_string(), "/root".to_string());
        env
    }

    pub(crate) fn with(mut self, name: &str, value: &str) -> Env {
        self.vars.insert(name.to_string(), value.to_string());
        self
    }
}

impl Environment for Env {
    fn var(&self, name: &str) -> Option<String> {
        if self.faulty.as_deref() == Some(name) {
            panic!("a fault looking up {name}");
        }
        self.vars.get(name).cloned()
    }

    fn home_of(&self, user: &str) -> Option<String> {
        self.homes.get(user).cloned()
    }
}

/// `src` lowered as `shell` under the fixture environment.
pub(crate) fn lower(shell: Shell, src: &str) -> Result<Script, ParseFailure> {
    PosixFrontend::new(Env::fixture()).parse(shell, src)
}

/// `src` lowered as bash under `env`.
pub(crate) fn lower_in(env: Env, src: &str) -> Result<Script, ParseFailure> {
    PosixFrontend::new(env).parse(Shell::Bash, src)
}

/// `src` lowered as bash, which must parse.
pub(crate) fn bash(src: &str) -> Script {
    lower(Shell::Bash, src).unwrap_or_else(|e| panic!("{src:?} is refused: {}", e.reason))
}

/// Every command's argv, in walk order (nested scripts where their
/// command stands).
pub(crate) fn argvs(script: &Script) -> Vec<Vec<String>> {
    script
        .commands()
        .into_iter()
        .map(|c| c.argv.clone())
        .collect()
}

/// Every command's program, in walk order.
pub(crate) fn programs(script: &Script) -> Vec<String> {
    script
        .commands()
        .into_iter()
        .map(|c| c.program().to_string())
        .collect()
}

/// Whether some command, nested ones included, runs exactly `argv`.
pub(crate) fn runs(script: &Script, argv: &[&str]) -> bool {
    argvs(script).iter().any(|a| a == argv)
}

/// The script in the shape Go's harness writes an `ir.Script`
/// (scripts/go-posix/lowering_dump_test.go).
pub(crate) fn ir(script: &Script) -> Value {
    let connector = |c: command_graph::Connector| match c {
        command_graph::Connector::First => "",
        command_graph::Connector::Sequence => ";",
        command_graph::Connector::And => "&&",
        command_graph::Connector::Or => "||",
    };
    let pipelines: Vec<Value> = script
        .pipelines
        .iter()
        .map(|p| {
            let commands: Vec<Value> = p
                .commands
                .iter()
                .map(|c| {
                    let mut m = serde_json::Map::new();
                    m.insert("argv".into(), json!(c.argv));
                    if !c.assignments.is_empty() {
                        let pairs: Vec<[&str; 2]> = c
                            .assignments
                            .iter()
                            .map(|a| [a.name.as_str(), a.value.as_str()])
                            .collect();
                        m.insert("assigns".into(), json!(pairs));
                    }
                    if !c.redirects.is_empty() {
                        let pairs: Vec<[&str; 2]> = c
                            .redirects
                            .iter()
                            .map(|r| [r.op.as_str(), r.target.as_str()])
                            .collect();
                        m.insert("redirs".into(), json!(pairs));
                    }
                    if !c.nested.is_empty() {
                        m.insert(
                            "nested".into(),
                            Value::Array(c.nested.iter().map(ir).collect()),
                        );
                    }
                    if c.job == command_graph::Job::Background {
                        m.insert("bg".into(), json!(true));
                    }
                    Value::Object(m)
                })
                .collect();
            json!({"conn": connector(p.connector), "cmds": commands})
        })
        .collect();
    Value::Array(pipelines)
}

/// Go's answer for one case in one dialect.
#[derive(serde::Deserialize, Clone, Debug)]
pub(crate) struct GoLowering {
    pub(crate) src: String,
    pub(crate) shell: String,
    pub(crate) ok: bool,
    #[serde(default)]
    pub(crate) ir: Option<Value>,
}

/// Every recorded case, in the order recorded.
pub(crate) fn go_lowerings() -> Vec<GoLowering> {
    include_str!("../fixtures/go/lowering.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded lowering"))
        .collect()
}

/// Every case's command line, as fixtures/lowering.jsonl lists them.
pub(crate) fn case_sources() -> Vec<String> {
    #[derive(serde::Deserialize)]
    struct Case {
        src: String,
    }
    include_str!("../fixtures/lowering.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Case>(line).expect("a case").src)
        .collect()
}

/// An answer in the shape compared with Go's: whether it lowered, and to
/// what.
pub(crate) fn answer(result: &Result<Script, ParseFailure>) -> Value {
    match result {
        Ok(script) => json!({"ok": true, "ir": ir(script)}),
        Err(_) => json!({"ok": false}),
    }
}

/// One lowering case the workspace's divergences list: the divergence's
/// id, the dialect and the command line.
#[derive(Clone, Debug)]
pub(crate) struct Listed {
    pub(crate) id: String,
    pub(crate) shell: String,
    pub(crate) src: String,
}

/// The lowering cases fixtures/divergences.yaml lists, each under the
/// divergence that lists it.
pub(crate) fn lowering_divergences() -> Vec<Listed> {
    let doc = serde_saphyr::from_str::<serde_json::Value>(include_str!(
        "../../../../../fixtures/divergences.yaml"
    ))
    .expect("fixtures/divergences.yaml parses");
    let mut listed = Vec::new();
    for entry in doc
        .get("divergences")
        .and_then(|v| v.as_array().map(Vec::as_slice))
        .expect("a divergences list")
    {
        let id = entry
            .get("id")
            .and_then(serde_json::Value::as_str)
            .expect("a divergence's id");
        assert!(
            entry
                .get("ruling")
                .and_then(serde_json::Value::as_str)
                .is_some(),
            "{id}: every divergence names its ruling"
        );
        for case in entry
            .get("lowering")
            .and_then(|v| v.as_array().map(Vec::as_slice))
            .unwrap_or_default()
        {
            let pair = case.as_array().expect("a [shell, command line] pair");
            let text = |i: usize| {
                pair.get(i)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_else(|| panic!("{id}: a [shell, command line] pair"))
                    .to_string()
            };
            listed.push(Listed {
                id: id.to_string(),
                shell: text(0),
                src: text(1),
            });
        }
    }
    listed
}

/// A small deterministic generator (xorshift64), so the fuzz pass is the
/// same pass every run.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new() -> Rng {
        Rng(0x9E37_79B9_7F4A_7C15)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number below `n` (which is not zero).
    pub(crate) fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n as u64).expect("below a usize")
    }
}
