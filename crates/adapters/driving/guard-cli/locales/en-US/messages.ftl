# Messages for the crate's errors. Each id is an error's code without the
# crate's name, which the build prefixes (angzarr_diagnostic::build); the
# variables are its args. The usage errors are Go ltk 0.7's words (cobra's,
# pflag's and clifmt's), which the binary's tests hold them to.

usage = { $ext_err_txt }
unknown-flag = unknown flag: { $flag }
unknown-shorthand = unknown shorthand flag: '{ $shorthand }' in { $arg }
unknown-command = unknown command "{ $command }" for "{ $program }"
needs-argument = flag needs an argument: { $flag }
unsupported-format = clifmt: unsupported format: "{ $value }" (supported: json, yaml, toml, text, markdown)
loadout-format = unknown format "{ $format }" (supported: yaml)
output = cannot write the output: { $ext_err_txt }
