# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

config-invalid = the config { $path } holds { $count } problem(s), so it has no effective rules to show
config-invalid-fix = run `ltk config validate` to list them, with the line each is on

unknown-shell = unknown --shell { $value } (known: { $known })
unknown-shell-fix = write one of the known dialects, or leave --shell out to follow the config and $SHELL
no-frontend = no frontend parses { $shell } commands
unknown-host-shell = $SHELL is { $value }, a shell ltk has no dialect for; the command was parsed as { $parsed_as }
unknown-host-shell-fix = set `defaults.shell` in the config, or pass --shell, to name the dialect
internal-error = internal error while analyzing { $subject }: { $detail }; recovered and { $outcome } this action. This is an ltk bug, not a problem with the command; please report it.

## `evaluate`: a call the hook host sent that no rule can be evaluated against.
ungated-tool = { $program } could not read { $engine } tool { $tool }'s payload — it matched the installed hook but is not in ltk's gated tool set, so no rule could be evaluated against it — and is denying this call rather than letting it through unchecked.
ungated-tool-fix = add { $tool } to the engine's gated tools and re-run '{ $program } manage install'
