# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build).

read-failed = cannot read { $path }: { $ext_err_txt }
write-failed = cannot write { $path }: { $ext_err_txt }
git-failed = { $what } failed: { $ext_err_txt }
