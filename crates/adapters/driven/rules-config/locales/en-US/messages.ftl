# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build).

unreadable = read config: { $path }: { $ext_err_txt }
refused = { $error }
upgrade-failed = cannot write the upgraded config { $path }: { $cause }
# Go ltk 0.7's note, after the program's name, word for word.
no-config = no rules config found (searched cwd and ancestors for { $searched }); nothing is being gated

## Loading. $kind is the document kind; $source is where it came from.
load-failed = { $kind } document: { $problem }
load-failed-at = { $kind } document { $source }: { $problem }
yaml = not YAML this reader takes: { $ext_err_txt }
yaml-fix = Fix the YAML at the line named, then run the command again.
root-not-a-mapping = the root must be a mapping, stamped with its format version
version-not-an-integer = `{ $key }` must be a non-negative integer, not "{ $text }"
too-new = version { $found } was written by a newer build; this build reads up to version { $current }
too-old = version { $found } is older than this build migrates; the oldest it reads is version { $oldest }
decode = the document does not decode: { $ext_err_txt }
decode-fix = A list key takes a YAML list (`path: ['*.rs']`, `command: [git, push]`); a single-value key takes one value.

## Inspecting. The problems of a whole document, each with its place.
unknown-key = { $at }: unknown key `{ $key }`; the keys allowed there are { $expected }
unknown-key-fix = { $key ->
    [version] The format generation is written `schema_version: 1`, not `version`.
   *[other] Check the spelling of `{ $key }`, or remove it.
}
