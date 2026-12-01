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

## `evaluate`: a call the hook host sent that no rule can be evaluated against.
ungated-tool = { $program } could not read { $engine } tool { $tool }'s payload — it matched the installed hook but is not in ltk's gated tool set, so no rule could be evaluated against it — and is denying this call rather than letting it through unchecked.
ungated-tool-fix = add { $tool } to the engine's gated tools and re-run '{ $program } manage install'
## The denial log (`defaults.log_denials`).
denial-not-logged = could not append the denial to the denial log ({ $detail }); the decision is unchanged
unknown-time = --since { $value } is no time
unknown-time-fix = write it as 2026-12-01T10:00:00Z (a UTC or offset time) or as a date, 2026-12-01
