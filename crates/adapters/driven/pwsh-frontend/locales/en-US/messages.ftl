# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build). Go ltk
# 0.7's (internal/ltk/frontend/pwsh/pwsh.go); where a third party's account
# rides along (the system's, PowerShell's) it is that party's words, which
# the parity rule exempts.

unavailable = powershell executable not found
timed-out = pwsh parse exceeded its { $deadline } deadline and was killed
run-failed = pwsh parse failed: { $ext_err_txt }: { $stderr }
undecodable = pwsh: decode parser output: { $ext_err_txt }
parse-errors = pwsh: parse error: { $detail }
