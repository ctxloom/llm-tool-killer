# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (angzarr_diagnostic::build). The
# words are Go ltk 0.7's (internal/ltk/scm/submodules.go); the system's
# account of a failed read is the host's own words, not Go's.

no-start = submodule lookup needs a start directory; got an empty path
unreadable = read { $path }: { $ext_err_txt }
unstatable = stat { $path }: { $ext_err_txt }
git-unreadable = read { $path }: { $ext_err_txt }
not-a-repository = { $path } is neither a directory nor a gitfile pointer: cannot tell where this repository ends
