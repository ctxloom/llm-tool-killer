//! Go ltk 0.7's recorded surface (`fixtures/go/surface.jsonl`, written by
//! `scripts/go-ltk-fixtures.sh`) and the workspace's list of deliberate
//! divergences from it (`fixtures/divergences.yaml`), for the parity tests
//! here and in the binary: a case a divergence lists must answer otherwise
//! than Go, and every other case as Go does.

/// One case of Go ltk's recorded surface: the words after the program's
/// name, and Go's exit code, stdout and stderr.
#[derive(serde::Deserialize, Clone, Debug)]
pub struct GoCase {
    pub args: Vec<String>,
    pub code: u8,
    pub stdout: String,
    pub stderr: String,
}

/// Every recorded case, in the order recorded.
pub fn go_surface() -> Vec<GoCase> {
    include_str!("../fixtures/go/surface.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).expect("a recorded case"))
        .collect()
}

/// The version string of the Go ltk the surface was recorded from.
pub fn go_version() -> String {
    #[derive(serde::Deserialize)]
    struct Version {
        version: String,
    }
    let version: Version =
        serde_json::from_str(include_str!("../fixtures/go/version.json")).expect("Go's version");
    version.version
}

/// One deliberate divergence from Go.
#[derive(Clone, Debug)]
pub struct Divergence {
    pub id: String,
    /// The ruling that makes it one.
    pub ruling: String,
    /// The surface cases it accounts for, by their words.
    pub surface: Vec<Vec<String>>,
    /// The config cases it accounts for, by their names.
    pub configs: Vec<String>,
    /// The `check` cases it accounts for, as `<config>/<case id>`
    /// (`-` for no config).
    pub checks: Vec<String>,
    /// The exit code the listed surface cases answer with, when it is not
    /// Go's.
    pub exit: Option<u8>,
    /// The `manage` cases (claude-settings' fixtures/go/manage.jsonl) it
    /// accounts for, by their names.
    pub manage: Vec<String>,
    /// The `evaluate` cases it accounts for, by their names
    /// (fixtures/go/evaluate.jsonl).
    pub evaluates: Vec<String>,
}

/// The workspace's divergences file, as written.
pub const DIVERGENCES: &str = include_str!("../../../../../fixtures/divergences.yaml");

/// Every divergence `DIVERGENCES` lists.
pub fn divergences() -> Vec<Divergence> {
    let doc = serde_saphyr::from_str::<serde_json::Value>(DIVERGENCES)
        .expect("fixtures/divergences.yaml parses");
    let words = |value: &serde_json::Value| -> Vec<String> {
        value
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|word| word.as_str().expect("a word").to_string())
            .collect()
    };
    doc.get("divergences")
        .and_then(|v| v.as_array().map(Vec::as_slice))
        .expect("a divergences list")
        .iter()
        .map(|entry| {
            let field = |name: &str| {
                entry
                    .get(name)
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_else(|| panic!("a divergence's {name}"))
                    .to_string()
            };
            Divergence {
                id: field("id"),
                ruling: field("ruling"),
                surface: entry
                    .get("surface")
                    .and_then(|v| v.as_array().map(Vec::as_slice))
                    .unwrap_or_default()
                    .iter()
                    .map(words)
                    .collect(),
                configs: entry.get("configs").map(words).unwrap_or_default(),
                checks: entry.get("checks").map(words).unwrap_or_default(),
                exit: entry
                    .get("exit")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|code| u8::try_from(code).ok()),
                manage: entry.get("manage").map(words).unwrap_or_default(),
                evaluates: entry.get("evaluates").map(words).unwrap_or_default(),
            }
        })
        .collect()
}

/// The config names Go's no-config note lists that ltk no longer reads
/// (owner ruling Q11, divergence `legacy-config-names-not-read`).
const GO_ONLY_CONFIG_NAMES: &str =
    ", llm-tool-killer.yaml, .llm-tool-killer.yaml, .config/llm-tool-killer.yaml";

/// Go's `text` (a recorded no-config note) as this binary words it: the
/// names it no longer reads left out of the list.
pub fn as_ours_note(text: &str) -> String {
    text.replace(GO_ONLY_CONFIG_NAMES, "")
}

/// The ids of the divergences that list the surface case `args`.
pub fn surface_divergences(args: &[String]) -> Vec<String> {
    divergences()
        .into_iter()
        .filter(|d| d.surface.iter().any(|listed| listed == args))
        .map(|d| d.id)
        .collect()
}

/// The ids of the divergences that list the `manage` case `name`.
pub fn manage_divergences(name: &str) -> Vec<String> {
    divergences()
        .into_iter()
        .filter(|d| d.manage.iter().any(|listed| listed == name))
        .map(|d| d.id)
        .collect()
}
