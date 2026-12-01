# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build). The words
# are Go ltk 0.7's.

settings-parse = parse existing settings: { $ext_err_txt }
settings-not-an-object = settings field "{ $key }" is not an object
settings-not-an-array = settings field "{ $key }" is not an array
settings-not-a-document = settings are not a JSON object
no-home = { $ext_err_txt }
