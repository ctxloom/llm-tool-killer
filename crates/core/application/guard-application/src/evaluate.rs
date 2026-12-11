//! `evaluate`: the hook. A payload on stdin, a decision on stdout (a deny in
//! the engine's wire, an allow nothing), notes on stderr, and always exit 0:
//! a hook host reads a non-zero exit as an allow, so a failing hook would
//! disable the guard. Every failure of the hook's own is a deny, in Go ltk
//! 0.7's words ([`FailClosed`]).
//!
//! The order is Go's, which decides which failure a payload meets first: the
//! engine, the `--shell`, the config, `@submodules`, the payload, an ungated
//! tool, the decision, then the one stateful step, confirm-by-repeat.
//!
//! **Confirm by repeat** lifts a denial a rule marks confirmable when the
//! agent repeats the same command (or the same file edit) inside the band
//! the first denial armed ([`confirm_policy`]); the band is kept in
//! `state.json` beside the resolved config, behind the [`ConfirmStores`]
//! port. `check` applies none of it.

use std::path::Path;
use std::str::FromStr;

use coded_diagnostic::{Arg, Diagnostic};
use command_graph::Shell;
use command_rules::document::{CommandMatchDocument, CommandRuleDocument, Document};
use command_rules::{CommandRule, Config, Decision, Denial};
use confirm_policy::{arm_reason, judge, key_of, too_early_reason, Repeat};
use guard_ports::config::{RulesSource, Submodules, Unloaded, Words};
use guard_ports::{
    Change, Clock, ConfirmStores, Denied, Environment, Frontend, HookEngine, LockBook, Request,
    WrapperExpander,
};

use crate::decide::{Decider, Force, Target, Verdict};
use crate::{DenialNotLogged, DenialRecord, Denials};
use crate::{FailClosed, HookNote};

/// The names `--shell` may take, as a deny lists them.
const KNOWN_SHELLS: &str = "sh, bash, zsh, mksh, pwsh, cmd";

/// The names tried for a config, in order, as the no-config note lists
/// them (`rules-config`'s SEARCHED).
const SEARCHED: &str = ".ltk/config.yaml, .ltk.yaml";

/// What the hook decides with.
pub struct Hook<'a> {
    /// Every hook engine this build speaks; the first is the default, which
    /// an unknown `--engine` that cannot be detected is denied in.
    pub engines: &'a [&'a dyn HookEngine],
    pub rules: &'a dyn RulesSource,
    pub submodules: &'a dyn Submodules,
    pub frontends: &'a [&'a dyn Frontend],
    pub wrappers: &'a dyn WrapperExpander,
    pub environment: &'a dyn Environment,
    pub words: &'a dyn Words,
    pub stores: &'a dyn ConfirmStores,
    /// Where the test locks are recorded.
    pub locks: &'a dyn LockBook,
    pub clock: &'a dyn Clock,
    /// Where a denial is logged, when the config asks for it.
    pub denials: Option<Denials<'a>>,
    /// The program's name, as every note and deny is worded with it.
    pub program: &'a str,
}

/// What the hook was run with.
#[derive(Clone, Debug)]
pub struct HookRequest<'a> {
    /// `--engine`.
    pub engine: &'a str,
    /// `--config`, if given.
    pub config: Option<&'a str>,
    /// `--shell`, as written.
    pub shell: Option<&'a str>,
    /// `--write-upgrades`.
    pub upgrade: bool,
    /// What stdin held, or why it could not be read.
    pub payload: Result<Vec<u8>, String>,
}

/// What the hook writes: its two streams and the exit its host's protocol
/// reads (0 for Claude Code, whose deny is on stdout; 2 for opencode's).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HookOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit: u8,
}

/// A decision's words: the reason, then the suggestion (Go's `Message`), never
/// empty: a deny that says nothing tells the agent nothing.
fn message(reason: &str, suggest: &str) -> String {
    match (reason.is_empty(), suggest.is_empty()) {
        (true, true) => {
            "denied by ltk (no reason or suggested alternative was configured for this rule)"
                .to_string()
        }
        (false, true) => reason.to_string(),
        (true, false) => format!("Use instead: {suggest}"),
        (false, false) => format!("{reason}\n\nUse instead: {suggest}"),
    }
}

/// The state file the overrides of a decision made under the config `config`
/// are kept in: a `.ltk` directory anchored to the resolved config, never
/// the working directory, so a host that runs its hooks in a subdirectory
/// finds the same file. Next to the config when it already lives in a
/// `.ltk` directory, else a `.ltk/` beside it; runtime state is never loose
/// in the project root, so `.gitignore`'s `.ltk/state.json` covers it.
pub fn state_path(config: Option<&str>) -> String {
    let beside = |dir: &str, name: &str| {
        if dir.is_empty() || dir == "." {
            name.to_string()
        } else if dir.ends_with('/') {
            format!("{dir}{name}")
        } else {
            format!("{dir}/{name}")
        }
    };
    let Some(config) = config else {
        return ".ltk/state.json".to_string();
    };
    let dir = Path::new(config)
        .parent()
        .map_or(String::new(), |p| p.display().to_string());
    let in_ltk = Path::new(&dir).file_name().is_some_and(|n| n == ".ltk");
    if in_ltk {
        beside(&dir, "state.json")
    } else {
        beside(&beside(&dir, ".ltk"), "state.json")
    }
}

/// What the hook has made ready to decide with.
struct Ready {
    config: command_rules::Config,
    /// The config's path, when one was found.
    path: Option<String>,
    forced: Option<Shell>,
}

impl Hook<'_> {
    /// The hook's whole run on `request`. It never fails: whatever goes
    /// wrong is a deny.
    pub fn evaluate(&self, request: HookRequest<'_>) -> HookOutput {
        let Some(engine) = self
            .engines
            .iter()
            .copied()
            .find(|e| e.name() == request.engine)
        else {
            return self.unknown_engine(&request);
        };
        let mut stderr = String::new();
        match self.run(engine, request, &mut stderr) {
            Ok(output) => output,
            Err(cause) => {
                let mut reason = self.words.message(&cause);
                if let Some(fix) = self.words.fix(&cause) {
                    reason.push_str("\nfix: ");
                    reason.push_str(&fix);
                }
                let denied = engine.deny(&reason);
                HookOutput {
                    stdout: denied.stdout,
                    stderr: denied.stderr,
                    exit: denied.exit,
                }
            }
        }
    }

    fn run(
        &self,
        engine: &dyn HookEngine,
        request: HookRequest<'_>,
        stderr: &mut String,
    ) -> Result<HookOutput, FailClosed> {
        let program = self.program.to_string();
        let ready = self.ready(&request, stderr)?;
        let input = request
            .payload
            .map_err(|why| FailClosed::PayloadUnreadable {
                program: program.clone(),
                why,
            })?;
        let tool_call = engine
            .decode(&input)
            .map_err(|why| FailClosed::PayloadUndecodable {
                program: program.clone(),
                why: self.words.message(&*why),
            })?;
        // The installed matcher fired (this call is running at all) but the
        // adapter does not read the tool: the narrow exception to the
        // hook's fail-open posture, since the alternative is a tool the
        // operator told ltk to gate evaluating as though no rule existed.
        if tool_call.ungated {
            return Err(FailClosed::UngatedTool {
                program,
                engine: engine.name().to_string(),
                tool: tool_call.tool_name,
            });
        }
        let decider = Decider {
            config: &ready.config,
            force: Force(ready.forced.or(tool_call.shell)),
            frontends: self.frontends,
            wrappers: self.wrappers,
            environment: self.environment,
            words: self.words,
        };
        let target = if tool_call.file_path.is_empty() {
            Target::Command(&tool_call.command)
        } else {
            Target::Path(&tool_call.file_path)
        };
        let verdict = match self.lock_refusal(ready.path.as_deref(), &tool_call.file_path)? {
            Some(denial) => Verdict::of(Decision::Deny(denial)),
            None => decider.decide(target),
        };
        if verdict.panicked {
            for warning in &verdict.warnings {
                stderr.push_str(&format!(
                    "{}: {}\n",
                    self.program,
                    self.words.message(&**warning)
                ));
            }
        }
        if !verdict.allow {
            if let Some(trouble) = self.logged(&verdict, &tool_call, &ready) {
                stderr.push_str(&trouble);
            }
        }
        let decided = self.confirmed(verdict, &tool_call, ready.path.as_deref(), stderr);
        Ok(self.said(engine, decided, ready.path.is_none(), stderr))
    }

    /// The built-in command rule that refuses `<program> unlock` to an
    /// agent's shell, ahead of every rule of the config: a lock only the
    /// owner may lift is no lock if the agent can run the verb. Not a
    /// document of the config, so no config can omit or reorder it.
    fn unlock_rule(&self) -> Result<CommandRule, FailClosed> {
        let finding = test_locks::Finding::UnlockRefused {
            program: self.program.to_string(),
        };
        let document = Document {
            rules: Some(vec![CommandRuleDocument {
                id: Some(test_locks::RULE_ID.to_string()),
                action: Some("deny".to_string()),
                message: Some(self.words.message(&finding)),
                matching: Some(CommandMatchDocument {
                    command: Some(vec![self.program.to_string(), "unlock".to_string()]),
                    ..CommandMatchDocument::default()
                }),
                ..CommandRuleDocument::default()
            }]),
            ..Document::default()
        };
        let unbuilt = |why: String| FailClosed::ConfigUnloaded {
            program: self.program.to_string(),
            why,
        };
        Config::from_document(document)
            .map_err(|why| unbuilt(why.to_string()))?
            .rules
            .into_iter()
            .next()
            .ok_or_else(|| unbuilt("the built-in unlock rule is missing".to_string()))
    }

    /// The denial a locked file's edit meets: the test lock, which no rule
    /// of the config can lift. None for a command (no `file_path`), a
    /// project that holds no lock record, or a path no lock refuses.
    fn lock_refusal(
        &self,
        config: Option<&str>,
        file_path: &str,
    ) -> Result<Option<Denial>, FailClosed> {
        if file_path.is_empty() {
            return Ok(None);
        }
        let Some(located) = self.locks.locate(config) else {
            return Ok(None);
        };
        let record = self
            .locks
            .read(&located.root)
            .map_err(|why| FailClosed::LocksUnreadable {
                program: self.program.to_string(),
                why: self.cause_words(&*why),
            })?;
        let refusal = test_locks::relative(&located.root, &located.cwd, file_path)
            .and_then(|path| record.refuses(&path, self.program));
        Ok(refusal.map(|finding| Denial {
            rule_id: test_locks::RULE_ID.to_string(),
            reason: self.words.message(&finding),
            suggest: String::new(),
            confirm: None,
        }))
    }

    /// The config and the dialect, or why the hook cannot decide: the
    /// `--shell`, the config, then `@submodules`, in Go's order.
    fn ready(&self, request: &HookRequest<'_>, stderr: &mut String) -> Result<Ready, FailClosed> {
        let program = self.program.to_string();
        // A typo'd --shell in the installed hook would otherwise be an
        // unsupported dialect at every parse, which the default
        // on_parse_error: allow turns into a permanent, silent allow-all.
        let forced = match request.shell {
            None | Some("") => None,
            Some(text) => Some(Shell::from_str(text).map_err(|_| FailClosed::BadShell {
                program: program.clone(),
                shell: text.to_string(),
                known: KNOWN_SHELLS.to_string(),
            })?),
        };
        let loaded = self.rules.load(request.config, request.upgrade).map_err(
            |(Unloaded::Failed(why) | Unloaded::Declined(why))| FailClosed::ConfigUnloaded {
                program: program.clone(),
                why: self.cause_words(&*why),
            },
        )?;
        if let (Some(upgraded), Some(path)) = (&loaded.upgraded, &loaded.path) {
            stderr.push_str(
                &self.note(HookNote::Upgraded {
                    program: program.clone(),
                    path: path.clone(),
                    generation: loaded
                        .generation
                        .map_or_else(String::new, |g| g.current.to_string()),
                    backup: upgraded.backup.clone(),
                }),
            );
        }
        let unresolved = |why: String| FailClosed::SubmodulesUnresolved {
            program: program.clone(),
            why,
        };
        let mut config = loaded.config;
        config.rules.insert(0, self.unlock_rule()?);
        let submodules = self
            .submodules
            .paths()
            .map_err(|why| unresolved(self.words.message(&*why)))?;
        config
            .expand_submodules(&submodules)
            .map_err(|why| unresolved(self.words.message(&why)))?;
        Ok(Ready {
            config,
            path: loaded.path,
            forced,
        })
    }

    /// The decision as the hook says it: nothing for an allow, a deny in the
    /// engine's wire, and the note an allow reached without analysis or a
    /// project nothing gates leaves.
    fn said(
        &self,
        engine: &dyn HookEngine,
        decided: Verdict,
        ungated_project: bool,
        stderr: &mut String,
    ) -> HookOutput {
        let mut denied = Denied::default();
        let mut encoded = String::new();
        if !decided.allow {
            denied = engine.deny(&message(&decided.reason, &decided.suggest));
        } else if decided.unanalyzed {
            let detail = if decided.parse_error.is_empty() {
                "reason unavailable".to_string()
            } else {
                decided.parse_error
            };
            encoded = self.note(HookNote::Unanalyzed {
                program: self.program.to_string(),
                detail,
            });
        }
        // A project that never configured ltk is not gated, by design, but
        // by design is not the same as invisible: say so, unless something
        // else has been said.
        if encoded.is_empty() && ungated_project {
            encoded = self.note(HookNote::NothingGated {
                program: self.program.to_string(),
                searched: SEARCHED.to_string(),
            });
        }
        stderr.push_str(&encoded);
        let mut said = std::mem::take(stderr).into_bytes();
        said.extend_from_slice(&denied.stderr);
        HookOutput {
            stdout: denied.stdout,
            stderr: said,
            exit: denied.exit,
        }
    }

    /// What a refusal says of itself, down to its cause. A refusal to load
    /// wraps its cause (`rules-config` says which document, `config` says
    /// which loader) for a person who asked for a command; the hook says
    /// what Go's loader said, the cause, since the agent relays it to the
    /// user as the reason a rule did not read.
    fn cause_words(&self, refusal: &dyn Diagnostic) -> String {
        let cause = refusal
            .args()
            .into_iter()
            .find_map(|(name, arg)| match arg {
                Arg::Nested(inner) if matches!(name, "error" | "problem") => Some(inner),
                _ => None,
            });
        match cause {
            Some(inner) => self.cause_words(&*inner),
            None => self.words.message(refusal),
        }
    }

    fn note(&self, note: HookNote) -> String {
        format!("{}\n", self.words.message(&note))
    }

    /// An `--engine` no adapter answers to: there is none to deny with, and
    /// guessing the default would put the deny in a wire the real host may
    /// not read, so the one that decodes the payload actually received is
    /// the host, and denies in its own wire.
    fn unknown_engine(&self, request: &HookRequest<'_>) -> HookOutput {
        let input = request.payload.as_deref().unwrap_or_default();
        let detected = (!input.is_empty())
            .then(|| {
                self.engines.iter().copied().find(|e| {
                    e.decode(input).is_ok_and(|r| {
                        !r.tool_name.is_empty() || !r.command.is_empty() || !r.file_path.is_empty()
                    })
                })
            })
            .flatten();
        // The default always resolves: a build with no engine has no hook.
        let engine = detected.or_else(|| self.engines.first().copied());
        let cause = FailClosed::UnknownEngine {
            program: self.program.to_string(),
            name: request.engine.to_string(),
        };
        let denied = engine
            .map(|e| e.deny(&self.words.message(&cause)))
            .unwrap_or_default();
        HookOutput {
            stdout: denied.stdout,
            stderr: denied.stderr,
            exit: denied.exit,
        }
    }

    /// Appends the denial to the denial log when the config asks for it. A
    /// log that cannot be written is a note, never a different decision.
    fn logged(&self, verdict: &Verdict, call: &Request, ready: &Ready) -> Option<String> {
        let denials = self.denials.as_ref()?;
        if !ready.config.defaults.log_denials {
            return None;
        }
        let (kind, text) = if call.file_path.is_empty() {
            ("command", &call.command)
        } else {
            ("path", &call.file_path)
        };
        let record = DenialRecord {
            time: crate::rfc3339(denials.clock.now_seconds()),
            rule_id: verdict.denial.as_ref().map(|d| d.rule_id.clone()),
            kind: kind.to_string(),
            decision: "deny".to_string(),
            shell: verdict.shell.map(|s| s.name().to_string()),
            command: crate::masked_and_cut(text),
        };
        let path = crate::log_path(ready.path.as_deref());
        crate::append_denial(denials, &path, &record)
            .err()
            .map(|why| {
                let trouble = DenialNotLogged {
                    detail: self.words.message(&*why),
                };
                format!("{}: {}\n", self.program, self.words.message(&trouble))
            })
    }

    /// The verdict after confirm-by-repeat.
    fn confirmed(
        &self,
        mut verdict: Verdict,
        call: &Request,
        config: Option<&str>,
        stderr: &mut String,
    ) -> Verdict {
        let confirm = match (&verdict.denial, verdict.allow) {
            (
                Some(Denial {
                    confirm: Some(c), ..
                }),
                false,
            ) if c.window_seconds > 0 => *c,
            _ => return verdict,
        };
        let key = key_of(&call.command, &call.file_path);
        let now = i64::try_from(self.clock.now_seconds()).unwrap_or(i64::MAX);
        let (delay, window) = (confirm.delay_seconds, confirm.window_seconds);
        let store = self.stores.at(&state_path(config));
        let mut consumed = false;
        let mut reason = verdict.reason.clone();
        let troubles = store.transact(
            &key,
            now,
            &mut |held| match judge(held, now, delay, window) {
                Repeat::Arm(band) => {
                    reason = arm_reason(&verdict.reason, delay, window);
                    Change::Set(band)
                }
                Repeat::TooEarly { remaining } => {
                    reason = too_early_reason(&verdict.reason, remaining);
                    Change::Keep
                }
                Repeat::Consume => {
                    consumed = true;
                    Change::Clear
                }
            },
        );
        if consumed {
            stderr.push_str(&self.note(HookNote::Repeated {
                program: self.program.to_string(),
            }));
        }
        // A store that could not be read or kept never changes the
        // decision: it only means the override may not take effect, which
        // the agent was just promised it would.
        if !troubles.is_empty() {
            let what: Vec<String> = troubles.iter().map(|t| self.words.message(&**t)).collect();
            stderr.push_str(&self.note(HookNote::StateTrouble {
                program: self.program.to_string(),
                what: what.join("\n"),
            }));
        }
        if consumed {
            // The override lifts the denial whole: an allow, analysed.
            return Verdict {
                allow: true,
                reason: String::new(),
                suggest: String::new(),
                unanalyzed: false,
                parse_error: String::new(),
                denial: None,
                ..verdict
            };
        }
        verdict.reason = reason;
        verdict
    }
}

#[cfg(test)]
#[path = "evaluate.test.rs"]
mod tests;
