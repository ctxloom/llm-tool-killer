# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build). A
# parser's own account of a syntax error is the parser's words (brush's,
# where Go's are mvdan's: the parity rule exempts them); the rest are Go ltk
# 0.7's (internal/ltk/frontend/shell/shell.go), or the port's own where Go
# has no such refusal.

syntax = { $ext_err_txt }
too-deep = { $shell } command nested more than { $limit } levels deep
too-many-expansions = { $shell } command holds more than { $limit } expansions
internal = internal error lowering { $shell } command: { $ext_err_txt }
