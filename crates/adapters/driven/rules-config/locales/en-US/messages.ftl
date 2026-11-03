# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (angzarr_diagnostic::build).

unreadable = read config: { $path }: { $ext_err_txt }
refused = { $error }
# Go ltk 0.7's note, after the program's name, word for word.
no-config = no rules config found (searched cwd and ancestors for { $searched }); nothing is being gated
