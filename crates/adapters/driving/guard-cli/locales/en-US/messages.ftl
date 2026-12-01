# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args, already quoted where Go quotes them. The words are
# Go ltk 0.7's (cobra's, pflag's and clifmt's), which the tests hold them to.

unknown-flag = unknown flag: { $flag }
unknown-shorthand = unknown shorthand flag: { $shorthand } in { $arg }
unknown-command = unknown command { $command } for { $program }
# cobra's suggestions: a blank line, the question, then each command meant
# on a line of its own after a tab (the arg holds those lines).
unknown-command-suggesting = unknown command { $command } for { $program }{"\u000A"}{"\u000A"}Did you mean this?{"\u000A"}{ $suggestions }
needs-argument = flag needs an argument: { $word }
bad-flag-syntax = bad flag syntax: { $word }
not-a-bool = invalid argument { $value } for { $flag } flag: strconv.ParseBool: parsing { $value }: invalid syntax
unsupported-format = clifmt: unsupported format: { $value } (supported: json, yaml, toml, text, markdown)
loadout-format = unknown format { $format } (supported: yaml)
# `config schema` is not Go's: these two are this port's own.
schema-version-invalid = --schema-version must be a non-negative integer, not { $text }
no-such-schema = no schema for config generation { $generation } (the generations are { $first } to { $last })
output = cannot write the output: { $ext_err_txt }
config-format = the config commands answer in text or json (--format text, --format json), not { $value }
check-needs-target = check needs a target: --command <command> or --path <file>
check-targets = --command and --path are mutually exclusive: check one or the other

# `evaluate` is Go's command; this refusal is this port's own.
unknown-hook-engine = unknown --engine { $engine }; this ltk answers the hook of: { $known }
