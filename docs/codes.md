# ltk's problem codes

The `code` of each problem `ltk config validate` lists (`problems[].code`),
and of each error the config verbs answer with. A code is **stable**: it is
never renamed or reused, and a new check gets a new code. The messages are
English and may be reworded; a client keys on the code.

A problem also carries `path` (where in the document: `rules[1].match.command[0]`,
`defaults.shell`, `schema_version`), `line` and `column` (both 1-based; the column
counts **UTF-16 code units**, as an LSP position's `character` does, plus one, so a
character outside the Basic Multilingual Plane, an emoji say, counts as two; where the
file has nothing for an absent field, the nearest place it has, the rule's own),
`rule_id` (the id of the rule it is in, when it has one), `message` and `fix`
(what to write instead, when there is one). Problems come in the order the file
reads them. The answer's JSON Schema is
`crates/core/application/guard-application/schemas/config-validate.schema.json`.

## `edit`: the fix as a replacement

Where a problem's fix is mechanical, the problem also carries `edit` beside its prose
`fix`: a replacement over a span of the config's text, in the shape of an LSP text edit.

```json
"edit": {"line": 16, "column": 14, "end_line": 16, "end_column": 20, "text": "subsequence"}
```

Lines and columns are 1-based, and columns count UTF-16 code units (an emoji before the
span moves it by two), as in the problem's own `column`; the end is exclusive; `text`
replaces what the span holds (empty text deletes it). A client applies it as it would any
quick fix. Where a fix is a choice, or something to write, `edit` is left out. Today the
mechanical ones are:

| Code | The edit |
|---|---|
| `rules-config-unknown-key` | renames a key that is a typo (one or two letters off a key that belongs there) to that key |
| `command-rules-removed-scalar-command` | replaces the scalar with the list it means, each word escaped as a pattern and quoted where YAML needs it (`go test` becomes `[go, test]`) |
| `command-rules-invalid-action`, `-invalid-mode`, `-invalid-alignment`, `-invalid-shell` | the value in lower case, when that is a known word (`Deny` becomes `deny`) |
| `command-rules-not-an-integer` | the seconds in decimal with no leading zero (`010` becomes `10`) |
| `command-rules-alignment-for-action` | on a deny, `align: subsequence` (an allow takes `prefix` or `exact`: a choice, no edit) |

The span of a problem found in a migrated file (an older generation) is where the file
has it; a migration needs no edit, since nothing is wrong.

## `--config FILE`

`check`, `config show`, `config validate` and `config schema` take `--config FILE`, to
read that file instead of the one the search finds (a copy an editor has not saved, say).
`config schema --config FILE` prints the schema of the generation the file was written as,
unless `--schema-version` names one. A file that cannot be read is a failure (exit 32).

## What a document that does not read, or does not fit, says

These are found on the YAML as a whole, every one of them listed. A document
with an unknown or removed key, or a stamp that is no integer, does not decode,
so the problems of its rules' values (the next section) are listed once those
are mended.

| Code | Message | Fix |
|---|---|---|
| `rules-config-yaml` | not YAML this reader takes: <ext_err_txt> | Fix the YAML at the line named, then run the command again. |
| `rules-config-root-not-a-mapping` | the root must be a mapping, stamped with its format version |  |
| `rules-config-version-not-an-integer` | `<key>` must be a non-negative integer, not "<text>" |  |
| `rules-config-too-new` | version <found> was written by a newer build; this build reads up to version <current> |  |
| `rules-config-too-old` | version <found> is older than this build migrates; the oldest it reads is version <oldest> |  |
| `rules-config-upgrade-failed` | cannot write the upgraded config <path>: <cause> |  |
| `rules-config-decode` | the document does not decode: <ext_err_txt> | A list key takes a YAML list (`path: ['*.rs']`, `command: [git, push]`); a single-value key takes one value. |
| `rules-config-unknown-key` | unknown key `<key>`; the keys allowed there are <expected> | `version` at the top: the format generation is written `schema_version: 1`; any other key: check its spelling, or remove it |

## Generations: what an older file is, and what is refused

A config is stamped `schema_version`. The generations are 0 (no stamp, or the
extension's `version: N`), 1 (Go ltk 0.7's schema, stamped 1) and 2 (current).
A file of an older generation is **migrated in memory, and that is no problem**:
`config validate` answers `valid: true` and `generation: {found, current, migrated: true}`.
The shapes that were removed (a scalar `match.command`, a scalar or string
`match.path`, `min_operands`, `unless_arg_contains`, a command rule that only names a
`path`) are read as their current form, as Go's fix texts say. Nothing is written
unless `--write-upgrades` is given to `check`, `config show` or `config validate`: the
file is then replaced with its current generation, its old bytes kept beside it as
`<file>.pre-<generation>`, and the answer carries `upgraded: {from, to, backup}`.
Only a config that holds no problem is written.

What no step can say (`min_operands` beside `align: exact`, a `path` beside command keys)
is refused with its removed-form code below. In a file stamped 2 the removed shapes are
problems, each listed.

## The removed forms

A shape the language once had, refused with the line that replaces it.

| Code | Message | Fix |
|---|---|---|
| `command-rules-removed-unless-arg-contains` | removed: use unless with a regex shape, e.g. unless: ['.+@.+'] | write `unless: ['.+@.+']`, a regex shape |
| `command-rules-removed-min-operands` | removed: append one '.*' operand pattern to match.command per required operand | append one `.*` pattern to `match.command` for each operand required |
| `command-rules-removed-match-path` | removed: a file-edit rule is its own kind; move this rule under path_rules | move the rule under `path_rules:` |
| `command-rules-removed-scalar-command` | removed: the scalar form is gone; write match.command as a list, e.g. [go, test] | write `match.command` as a list, e.g. `[go, test]` |

## What a rule or a default gets wrong

Every one is listed, a rule's several included, once the document decodes.

| Code | Message | Fix |
|---|---|---|
| `command-rules-missing-id` | missing id | give the rule an `id:`, unique across rules and path_rules |
| `command-rules-duplicate-id` | duplicate rule id | rename one of the rules: an id is unique across rules and path_rules |
| `command-rules-invalid-action` | invalid action (want allow or deny): <value> | write `action: deny` or `action: allow` |
| `command-rules-invalid-mode` | invalid mode (want enable, confirm, or disable): <value> | write `mode: enable`, `mode: confirm` or `mode: disable` |
| `command-rules-no-conditions` | match has no conditions | give the match at least one condition: `command`, `args_any`, `args_all`, `unless`, `shells` or `backgrounded: true` (a path rule: `path`) |
| `command-rules-invalid-shell` | unknown shell <value> | name a shell ltk knows: sh, bash, zsh, mksh, pwsh or cmd |
| `command-rules-invalid-glob` | invalid glob: <pattern> | write a doublestar glob (`*`, `?`, `[..]`, a brace group for alternatives, `**`); a trailing `/` means the whole subtree |
| `command-rules-empty-pattern` | empty pattern | remove the empty entry, or write the pattern it should be |
| `command-rules-pattern-too-long` | invalid pattern: longer than <max> bytes | shorten the pattern, or split it across entries |
| `command-rules-invalid-pattern` | invalid pattern <pattern>: <ext_err_txt> (RE2 has no lookaround or backreferences; express a negation with unless or an allow rule above the deny) | write an RE2 pattern: no lookaround and no backreferences; express a negation with `unless` or an allow rule above the deny |
| `command-rules-option-in-command` | option pattern in match.command; operands only — put options in args_all/args_any/unless: <pattern> | move the option into `args_all`, `args_any` or `unless`; `match.command` takes the program and its operands |
| `command-rules-args-on-allow` | args_any/args_all on an allow rule: a position-blind positive predicate widens what the allow clears; allows are purely positional (match.command), narrowed only by unless | move the condition into `unless`, or make the rule a deny |
| `command-rules-invalid-alignment` | invalid align (want prefix, exact, or subsequence): <value> | write `align: prefix`, `exact` or `subsequence` |
| `command-rules-alignment-for-action` | align does not suit the action: allow takes prefix or exact, deny takes subsequence: <align> on <action> | an allow takes `prefix` or `exact`; a deny takes `subsequence` |
| `command-rules-alignment-needs-command` | align needs match.command | add `match.command`, or remove `align` |
| `command-rules-deny-unexplained` | a deny rule needs a message (or a suggest) — without one the agent is told "deny" with no reason and no alternative | add a `message:` saying why, and a `suggest:` giving the alternative |
| `command-rules-confirm-needs-window` | mode confirm needs a window; set window_seconds or defaults.repeat_window_seconds | set `window_seconds:` on the rule, or `defaults.repeat_window_seconds:` |
| `command-rules-confirm-window-too-long` | confirm window exceeds the maximum of <max> seconds: <window> | use a window of 30 seconds or less |
| `command-rules-delay-not-below-window` | delay_seconds must be less than the confirm window: <delay> >= <window> | make `delay_seconds` smaller than the window |
| `command-rules-not-an-integer` | not a decimal integer: <text> (write seconds in decimal, with no leading zero) | write the seconds in decimal, with no leading zero: `30`, not `030` |

## The error `config show` declines with

`ltk config show` has no effective rules to show for a config that holds
problems. It answers with the error envelope (`{code, args, message, fix?}`
on stderr, exit 48), and `ltk config validate` lists them.

| Code | Message | Fix |
|---|---|---|
| `guard-application-config-invalid` | the config <path> holds <count> problem(s), so it has no effective rules to show | run `ltk config validate` to list them, with the line each is on |

## What `check` says beside its answer

`ltk check` carries warnings in its answer (`warnings[]`, each `{code, message}`) and on
stderr, and refuses with the error envelope.

| Code | Message | Fix |
|---|---|---|
| `guard-application-unknown-host-shell` | $SHELL is <value>, a shell ltk has no dialect for; the command was parsed as <parsed_as> | set `defaults.shell` in the config, or pass --shell, to name the dialect |
| `guard-application-internal-error` | internal error while analyzing <subject>: <detail>; recovered and <outcome> this action. This is an ltk bug, not a problem with the command; please report it. |  |
| `guard-application-unsupported-shell` | unsupported shell: "<shell>" (no frontend reads the dialect; the command is decided as one that does not parse) |  |
| `guard-application-unknown-shell` | unknown --shell <value> (known: <known>) | write one of the known dialects, or leave --shell out to follow the config and $SHELL |
| `guard-application-denial-not-logged` | could not append the denial to the denial log (<detail>); the decision is unchanged (said beside the answer, once, when `defaults.log_denials` is on) |  |
| `guard-application-unknown-time` | --since <value> is no time (`ltk log` declines it, exit 48) | write it as 2026-12-01T10:00:00Z (a UTC or offset time) or as a date, 2026-12-01 |
| `guard-cli-check-needs-target` | check needs a target: --command <command> or --path <file> |  |
| `guard-cli-check-targets` | --command and --path are mutually exclusive: check one or the other |  |

## `check` against a config that has problems

`check` against a config that cannot be loaded does not decide: it is refused, exit 48,
with the error envelope on stderr:

```json
{"code": "rules-config-refused",
 "args": {"error": {"code": "rules-config-load-failed-at",
                    "args": {"kind": "ltk config",
                             "problem": {"code": "rules-config-too-new", "args": {...}, "message": "..."},
                             "source": "/abs/path/.ltk.yaml"}, "message": "..."}},
 "message": "ltk config document /abs/path/.ltk.yaml: version 9 was written by a newer build; ..."}
```

The reader that loads a config for a decision stops at the first problem: the stable code
of that problem is `args.error.args.problem.code` (a code of the tables below), and
`source` is the file. The envelope carries no `fix` and no place. To list every problem
with its line, column, `fix` and `edit`, run `ltk config validate` on the same file (it
answers the same config with all of them, and exit 48 too). `check` has no half answer: a
config that is partly good decides nothing. A config file that cannot be read at all is
`rules-config-unreadable`, exit 32 (`--config FILE` naming a file that is not there
included).

| Code | Message | Fix |
|---|---|---|
| `rules-config-refused` | the config does not load: the first problem, in the loader's words |  |
| `rules-config-unreadable` | read config: <path>: <cause> |  |

## What the hook (`ltk evaluate`) says

`ltk evaluate` answers every failure of its own as a DENY (exit 0 in Claude Code's wire, the default
`--engine`, where the deny is a decision on stdout; exit 2 with the reason on stderr in opencode's, the
only exit its plugin blocks on; a hook host reads any other exit as an allow). An `--engine` no
adapter answers to is a deny too, in the wire of the engine the payload decodes in, worded as Go ltk 0.7 words it; the agent relays the reason. It writes its notes on
stderr, which a host shows only in its debug log, and never changes a decision for them.

| Code | Message | Fix |
|---|---|---|
| `guard-application-deny-unknown-engine` | <program> is misconfigured: unknown --engine <name>; denying everything it guards until the hook command is fixed |  |
| `guard-application-deny-unknown-shell` | <program> is misconfigured: unknown --shell <shell> (known: <known>); denying everything it guards until the hook command is fixed |  |
| `guard-application-deny-config-unloaded` | <program> could not load its rules config and is denying everything it guards until the config is fixed: <why> |  |
| `guard-application-deny-submodules-unresolved` | <program> could not resolve the @submodules rule sentinel and is denying everything it guards until it is fixed: <why> |  |
| `guard-application-deny-payload-unreadable` | <program> could not read the hook payload and is denying this action: <why> |  |
| `guard-application-deny-payload-undecodable` | <program> could not parse the hook payload and is denying this action: <why> |  |
| `guard-application-deny-ungated-tool` | <program> could not read <engine> tool <tool>'s payload — it matched the installed hook but is not in <program>'s gated tool set, so no rule could be evaluated against it — and is denying this call rather than letting it through unchecked. | add <tool> to the engine's gated tools and re-run '<program> manage install' |
| `guard-application-note-repeated` | <program>: command repeated within the override window — allowing. |  |
| `guard-application-note-state-trouble` | <program>: could not read or persist confirm-by-repeat state (<what>) — the override may not take effect |  |
| `guard-application-note-unanalyzed` | <program>: could not fully analyze this command (<detail>); allowed per defaults.on_parse_error (default: allow) |  |
| `guard-application-note-nothing-gated` | <program>: no rules config found (searched cwd and ancestors for <searched>); nothing is being gated |  |
| `guard-application-note-upgraded` | <program>: upgraded <path> to generation <generation> (the previous file is kept as <backup>) |  |
| `guard-application-deny-locks-unreadable` | <program> could not read its lock file and is denying every file edit until the lock file is fixed: <why> |  |
| `test-locks-edit-locked` | test-lock: <path> is a reviewed red test (red commit <commit>); stop and ask the owner | the owner runs `<program> unlock <path>` |
| `test-locks-record-protected` | test-lock: <path> is the lock record, written by lock and unlock only |  |
| `test-locks-config-protected` | test-lock: <path> holds the rules that guard this project's locks (once a lock exists) |  |
| `test-locks-unlock-refused` | test-lock: `<program> unlock` is the owner's, refused to an agent's shell |  |
| `test-locks-not-a-test-file` | <path> is not a test file a lock can hold |  |
| `test-locks-inline-test-module` | <path> holds its tests inline in a production file | move them to a *.test.rs file first |
| `test-locks-nothing-to-lock` / `-no-project` / `-outside-project` / `-no-such-file` / `-not-locked` | a lock verb's refusals (exit 48) |  |
| `test-locks-drift-changed` / `test-locks-drift-missing` | `locks check`: a locked file differs from what was locked, or is gone (exit 48) |  |
| `test-locks-file-invalid` | the lock file is not a lock record |  |
| `lock-store-read-failed` / `-write-failed` / `-git-failed` | the lock record or git could not be read, written or run (exit 32) |  |
| `claude-hook-undecodable` | <detail> (the decoder's account of a payload that is no hook payload) |  |
| `confirm-store-unreadable` | read <path>: <ext_err_txt> |  |
| `confirm-store-corrupt` | decode <path>: <ext_err_txt> (every live override was discarded) |  |
| `confirm-store-unwritable` | write <path>: <ext_err_txt> |  |
| `confirm-store-unlocked` | lock <path>: <ext_err_txt> (the override is neither read nor kept) |  |
| `guard-cli-decision-not-written` | write decision: <ext_err_txt> (the one failure of the hook that is an error: exit 32, said as every failure is) |  |

## Exit codes

| Exit | Meaning |
|---|---|
| 0 | the answer was given (`validate`: the config is valid, or there is none) |
| 32 | something broke: the config could not be read |
| 48 | the state or the request forbids it: `validate` of a config with problems (after its answer), `show` or `check` of one (`rules-config-refused`), a usage error or unknown verb, a `--format` the verbs do not speak |
