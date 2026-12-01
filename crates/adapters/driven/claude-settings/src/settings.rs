//! The merge of a PreToolUse command hook into a Claude Code settings
//! document, and its removal, as Go ltk 0.7 does them over the untyped
//! document: everything else in it is kept as it was.

use guard_ports::{EngineError, HookSource, HookStatus, Installed, MatcherUpgrade, Uninstalled};
use std::collections::BTreeMap;

use crate::json::{self, Json};

use crate::canonical::canonical;

type Map = BTreeMap<String, Json>;

/// The tools ltk gates, which the installed matcher names. One list for the
/// matcher a hook is installed under and the tools its payload is read for.
const GATED_TOOLS: [&str; 6] = [
    "Bash",
    "PowerShell",
    "Edit",
    "Write",
    "MultiEdit",
    "NotebookEdit",
];

const HOOKS: &str = "hooks";
const PRE_TOOL_USE: &str = "PreToolUse";
const MATCHER: &str = "matcher";
const COMMAND: &str = "command";

/// The matcher Claude Code evaluates as an exact list of tool names.
fn matcher() -> String {
    GATED_TOOLS.join("|")
}

/// The settings document: the first JSON value of `existing`, which must be
/// an object (and what follows it is ignored, as Go's decoder ignores it); an
/// empty file is an empty document. A null document is none: Go ltk reads it
/// as a nil map, which it can read from and not merge into.
fn decode(existing: &[u8]) -> Result<Option<Map>, EngineError> {
    if String::from_utf8_lossy(existing).trim().is_empty() {
        return Ok(Some(Map::new()));
    }
    match json::parse(existing) {
        Ok(Json::Object(settings)) => Ok(Some(settings)),
        Ok(Json::Null) => Ok(None),
        Ok(other) => Err(EngineError::Parse {
            ext_err_txt: format!(
                "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
                other.kind()
            ),
        }),
        Err(ext_err_txt) => Err(EngineError::Parse { ext_err_txt }),
    }
}

/// `settings[key]` as an object: absent or null is an empty one.
fn child_map(settings: &Map, key: &str) -> Result<Map, EngineError> {
    match settings.get(key) {
        None | Some(Json::Null) => Ok(Map::new()),
        Some(Json::Object(map)) => Ok(map.clone()),
        Some(_) => Err(EngineError::NotAnObject {
            key: key.to_string(),
        }),
    }
}

/// `settings[key]` as an array: absent or null is an empty one.
fn child_array(settings: &Map, key: &str) -> Result<Vec<Json>, EngineError> {
    match settings.get(key) {
        None | Some(Json::Null) => Ok(Vec::new()),
        Some(Json::Array(items)) => Ok(items.clone()),
        Some(_) => Err(EngineError::NotAnArray {
            key: key.to_string(),
        }),
    }
}

/// Whether `hook` is a command hook running `command`.
fn runs(hook: &Json, command: &str) -> bool {
    hook.get(COMMAND).and_then(Json::as_str) == Some(command)
}

/// The inner hooks of a PreToolUse entry, if it is an object holding a list.
fn inner(entry: &Json) -> Option<&Vec<Json>> {
    entry.as_object()?.get(HOOKS)?.as_array()
}

/// Merge a PreToolUse command hook running `command` into `existing`.
/// Idempotent; an installed hook under another matcher is upgraded in place.
pub(crate) fn install(existing: &[u8], command: &str) -> Result<Installed, EngineError> {
    // Go panics here, writing into a nil map: refused.
    let mut settings = decode(existing)?.ok_or(EngineError::NotADocument)?;
    let mut hooks = child_map(&settings, HOOKS)?;
    let mut pre = child_array(&hooks, PRE_TOOL_USE)?;
    let wanted = matcher();
    let mut upgraded = None;
    let found = pre
        .iter_mut()
        .find(|entry| inner(entry).is_some_and(|hs| hs.iter().any(|h| runs(h, command))));
    match found {
        None => pre.push(Json::Object(BTreeMap::from([
            (MATCHER.to_string(), Json::String(wanted)),
            (
                HOOKS.to_string(),
                Json::Array(vec![Json::Object(BTreeMap::from([
                    ("type".to_string(), Json::String("command".to_string())),
                    (COMMAND.to_string(), Json::String(command.to_string())),
                ]))]),
            ),
        ]))),
        Some(entry) => {
            let current = entry.get(MATCHER).and_then(Json::as_str);
            if current != Some(wanted.as_str()) {
                upgraded = Some(MatcherUpgrade {
                    old: current.unwrap_or_default().to_string(),
                    new: wanted.clone(),
                });
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert(MATCHER.to_string(), Json::String(wanted));
                }
            }
        }
    }
    hooks.insert(PRE_TOOL_USE.to_string(), Json::Array(pre));
    settings.insert(HOOKS.to_string(), Json::Object(hooks));
    Ok(Installed {
        settings: canonical(&Json::Object(settings)),
        upgraded,
    })
}

/// Remove the PreToolUse inner hooks running `command`, pruning the entries
/// and keys that become empty, but only when something was removed: an empty
/// container the user wrote is theirs to keep.
pub(crate) fn uninstall(existing: &[u8], command: &str) -> Result<Uninstalled, EngineError> {
    let Some(mut settings) = decode(existing)? else {
        // Nothing to remove from nothing, written as it reads.
        return Ok(Uninstalled {
            settings: canonical(&Json::Null),
            removed: false,
        });
    };
    let mut hooks = child_map(&settings, HOOKS)?;
    let pre = child_array(&hooks, PRE_TOOL_USE)?;
    let (kept, removed) = remove_entries(pre, command);
    if !removed {
        return Ok(Uninstalled {
            settings: canonical(&Json::Object(settings)),
            removed: false,
        });
    }
    if kept.is_empty() {
        hooks.remove(PRE_TOOL_USE);
    } else {
        hooks.insert(PRE_TOOL_USE.to_string(), Json::Array(kept));
    }
    if hooks.is_empty() {
        settings.remove(HOOKS);
    } else {
        settings.insert(HOOKS.to_string(), Json::Object(hooks));
    }
    Ok(Uninstalled {
        settings: canonical(&Json::Object(settings)),
        removed: true,
    })
}

/// `pre` without the inner hooks running `command`, and without any entry
/// that is left with no inner hook; whether one was dropped.
fn remove_entries(pre: Vec<Json>, command: &str) -> (Vec<Json>, bool) {
    let mut kept = Vec::new();
    let mut removed = false;
    for mut entry in pre {
        let Some(hooks) = inner(&entry) else {
            kept.push(entry);
            continue;
        };
        let left: Vec<Json> = hooks
            .iter()
            .filter(|h| !runs(h, command))
            .cloned()
            .collect();
        if left.len() < hooks.len() {
            removed = true;
        }
        if left.is_empty() {
            continue;
        }
        if let Some(map) = entry.as_object_mut() {
            map.insert(HOOKS.to_string(), Json::Array(left));
        }
        kept.push(entry);
    }
    (kept, removed)
}

/// Whether `command` is ltk evaluating: a program whose file name is `ltk`
/// (a path to it too), then `evaluate`, then whatever flags.
fn is_ltk(command: &str) -> bool {
    let mut words = command.split_whitespace();
    let program = words.next().unwrap_or_default();
    let name = program.rsplit(['/', '\\']).next().unwrap_or_default();
    let name = name.strip_suffix(".exe").unwrap_or(name);
    name == "ltk" && words.next() == Some("evaluate")
}

/// Whether `entry` is exactly what [`install`] writes: a matcher and the one
/// command hook, and nothing else in either.
fn written_by_install(entry: &Json) -> bool {
    let keys = |value: &Json, keys: [&str; 2]| {
        value
            .as_object()
            .is_some_and(|map| map.len() == 2 && keys.iter().all(|key| map.contains_key(*key)))
    };
    let [only] = inner(entry).map(Vec::as_slice).unwrap_or_default() else {
        return false;
    };
    keys(entry, [HOOKS, MATCHER])
        && entry.get(MATCHER).and_then(Json::as_str).is_some()
        && keys(only, ["type", COMMAND])
        && only.get("type").and_then(Json::as_str) == Some("command")
}

/// What `existing` holds for ltk's hook: the first PreToolUse command hook
/// that is ltk evaluating, its command, whether its entry's matcher is the
/// one [`install`] writes and whether the entry is written the way install
/// writes it. Nothing is changed, and a document install would refuse is
/// refused.
pub(crate) fn status(existing: &[u8]) -> Result<Option<HookStatus>, EngineError> {
    let Some(settings) = decode(existing)? else {
        return Ok(None);
    };
    let hooks = child_map(&settings, HOOKS)?;
    let pre = child_array(&hooks, PRE_TOOL_USE)?;
    let wanted = matcher();
    Ok(pre.iter().find_map(|entry| {
        let command = inner(entry)?
            .iter()
            .filter_map(|hook| hook.get(COMMAND).and_then(Json::as_str))
            .find(|command| is_ltk(command))?;
        Some(HookStatus {
            command: command.to_string(),
            matcher_current: entry.get(MATCHER).and_then(Json::as_str) == Some(wanted.as_str()),
            source: if written_by_install(entry) {
                HookSource::Ltk
            } else {
                HookSource::Other
            },
        })
    }))
}
