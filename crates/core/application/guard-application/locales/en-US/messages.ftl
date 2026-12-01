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
