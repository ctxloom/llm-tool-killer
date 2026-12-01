# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build). Go ltk
# 0.7's words where it has them (internal/ltk/state/state.go: read, decode,
# atomic write); a third party's account (the system's, the decoder's) is
# that party's.

unreadable = read { $path }: { $ext_err_txt }
corrupt = decode { $path }: { $ext_err_txt } (every live override was discarded)
unwritable = write { $path }: { $ext_err_txt }
unlocked = lock { $path }: { $ext_err_txt } (the override is neither read nor kept)
