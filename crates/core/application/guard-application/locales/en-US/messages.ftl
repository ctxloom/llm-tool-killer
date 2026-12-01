# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build). The
# values of quoted args are quoted as Go quotes them. The words are Go ltk
# 0.7's `manage`.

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
