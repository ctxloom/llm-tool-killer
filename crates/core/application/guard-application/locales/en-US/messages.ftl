# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args.

config-invalid = the config { $path } holds { $count } problem(s), so it has no effective rules to show
config-invalid-fix = run `ltk config validate` to list them, with the line each is on
