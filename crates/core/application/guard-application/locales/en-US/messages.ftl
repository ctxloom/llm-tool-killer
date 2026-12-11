# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

config-invalid = the config { $path } holds { $count } problem(s), so it has no effective rules to show
config-invalid-fix = run `ltk config validate` to list them, with the line each is on

unknown-shell = unknown --shell { $value } (known: { $known })
unknown-shell-fix = write one of the known dialects, or leave --shell out to follow the config and $SHELL
unknown-host-shell = $SHELL is { $value }, a shell ltk has no dialect for; the command was parsed as { $parsed_as }
unknown-host-shell-fix = set `defaults.shell` in the config, or pass --shell, to name the dialect
internal-error = internal error while analyzing { $subject }: { $detail }; recovered and { $outcome } this action. This is an ltk bug, not a problem with the command; please report it.
# Go ltk 0.7's (internal/ltk/frontend/frontend.go: ErrUnsupportedShell, `%w: %q`).
unsupported-shell = unsupported shell: "{ $shell }"

## What `manage` says as it goes (on stderr, after the program's name).
global-drops-config = --global installs apply in every project, so the hook is installed without --config { $config }; each project's rules are found by evaluate's own search
matcher-upgraded = upgraded the installed hook's matcher ({ $old } → { $new })
installed = installed hook for { $engine }{"\u000A"}  settings: { $settings }{"\u000A"}  command:  { $command }
nothing-to-uninstall = nothing to uninstall ({ $path } not found)
no-matching-hook = no matching hook found in { $path } (nothing removed)
removed = removed hook for { $engine } from { $path }
rules-kept = { $path } already exists — keeping your rules (use --force to overwrite; the old file is backed up to { $path }.bak)
rules-backed-up = backed up existing rules to { $backup } before overwriting
rules-written = wrote rules file { $path } (edit it to taste)

## Why `manage` refuses.
bin-blank = --bin must name the ltk invocation the hook should run: an empty value builds a hook command that can never execute, and Claude Code treats a failed hook as an allow
unknown-engine = unknown engine { $name }
no-engine-detected = no LLM agent config detected here; pass --engine to choose one
read-settings = read { $path }: { $ext_err_txt }
write-settings = write { $path }: { $ext_err_txt }
empty-settings = refusing to write an empty { $path } (the engine produced no settings)
defaults-unparseable = the built-in default rules do not parse (this is a bug in ltk): { $ext_err_txt }
defaults-empty = refusing to write { $path }: the built-in default rule set contains no rules, which would install a guard that allows everything (use --no-default-rules for a deliberately empty config)
check-rules-file = check for an existing rules file: { $ext_err_txt }
backup-failed = back up { $path }: { $ext_err_txt }
write-rules = write rules file { $path }: { $ext_err_txt }
make-directory = mkdir { $path }: { $ext_err_txt }

## The denial log (`defaults.log_denials`).
denial-not-logged = could not append the denial to the denial log ({ $detail }); the decision is unchanged
unknown-time = --since { $value } is no time
unknown-time-fix = write it as 2026-12-01T10:00:00Z (a UTC or offset time) or as a date, 2026-12-01

## The hook's deny reasons (Go ltk 0.7's, word for word: evaluate.go). Each is
## what a deny carries when the hook cannot decide, and each is a deny
## because a hook host reads a failing hook as an allow.

deny-unknown-engine = { $program } is misconfigured: unknown --engine { $name }; denying everything it guards until the hook command is fixed
deny-unknown-shell = { $program } is misconfigured: unknown --shell { $shell } (known: { $known }); denying everything it guards until the hook command is fixed
deny-config-unloaded = { $program } could not load its rules config and is denying everything it guards until the config is fixed: { $why }
deny-submodules-unresolved = { $program } could not resolve the @submodules rule sentinel and is denying everything it guards until it is fixed: { $why }
deny-locks-unreadable = { $program } could not read its lock file and is denying every file edit until the lock file is fixed: { $why }
deny-payload-unreadable = { $program } could not read the hook payload and is denying this action: { $why }
deny-payload-undecodable = { $program } could not parse the hook payload and is denying this action: { $why }
deny-ungated-tool = { $program } could not read { $engine } tool { $tool }'s payload — it matched the installed hook but is not in { $program }'s gated tool set, so no rule could be evaluated against it — and is denying this call rather than letting it through unchecked.
deny-ungated-tool-fix = add { $tool } to the engine's gated tools and re-run '{ $program } manage install'

## What the hook says on stderr, on the channel a host shows only in its
## debug log: a note, never a decision.

note-repeated = { $program }: command repeated within the override window — allowing.
note-state-trouble = { $program }: could not read or persist confirm-by-repeat state ({ $what }) — the override may not take effect
note-unanalyzed = { $program }: could not fully analyze this command ({ $detail }); allowed per defaults.on_parse_error (default: allow)
note-nothing-gated = { $program }: no rules config found (searched cwd and ancestors for { $searched }); nothing is being gated
note-upgraded = { $program }: upgraded { $path } to generation { $generation } (the previous file is kept as { $backup })
