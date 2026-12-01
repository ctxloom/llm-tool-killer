# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build).

not-json = the hook payload is not JSON: { $ext_err_txt }
not-an-object = the hook payload is not a JSON object
no-tool = the hook payload names no tool
not-before-a-tool = the hook payload is for { $event }, and ltk gates a call before the tool runs (tool.before)
