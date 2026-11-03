# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (angzarr_diagnostic::build); the
# variables are its args, a value already quoted where Go quotes it. The
# words are Go ltk 0.7's (internal/ltk/rules/errors.go and the RuleError's
# own), which the config reader's parity tests hold them to.

## Where a refusal is: Go's RuleError location.

at-rule = rule { $id }: { $field }
at-index = { $list }[{ $index }]: { $field }
at-defaults = defaults.{ $field }

## Why.

missing-id = { $at }: missing id
duplicate-id = { $at }: duplicate rule id
invalid-action = { $at }: invalid action (want allow or deny): { $value }
invalid-mode = { $at }: invalid mode (want enable, confirm, or disable): { $value }
no-conditions = { $at }: match has no conditions
invalid-shell = { $at }: unknown shell { $value }
invalid-glob = { $at }: invalid glob: { $pattern }
empty-pattern = { $at }: empty pattern
pattern-too-long = { $at }: invalid pattern: longer than { $max } bytes
# The detail is the regex engine's own account, not Go's regexp's.
invalid-pattern = { $at }: invalid pattern { $pattern }: { $ext_err_txt } (RE2 has no lookaround or backreferences; express a negation with unless or an allow rule above the deny)
option-in-command = { $at }: option pattern in match.command; operands only — put options in args_all/args_any/unless: { $pattern }
args-on-allow = { $at }: args_any/args_all on an allow rule: a position-blind positive predicate widens what the allow clears; allows are purely positional (match.command), narrowed only by unless
invalid-alignment = { $at }: invalid align (want prefix, exact, or subsequence): { $value }
alignment-for-action = { $at }: align does not suit the action: allow takes prefix or exact, deny takes subsequence: { $align } on { $action }
alignment-needs-command = { $at }: align needs match.command
deny-unexplained = { $at }: a deny rule needs a message (or a suggest) — without one the agent is told "deny" with no reason and no alternative
confirm-needs-window = { $at }: mode confirm needs a window; set window_seconds or defaults.repeat_window_seconds
confirm-window-too-long = { $at }: confirm window exceeds the maximum of { $max } seconds: { $window }
delay-not-below-window = { $at }: delay_seconds must be less than the confirm window: { $delay } >= { $window }
removed-unless-arg-contains = { $at }: removed: use unless with a regex shape, e.g. unless: ['.+@.+']
removed-min-operands = { $at }: removed: append one '.*' operand pattern to match.command per required operand
removed-match-path = { $at }: removed: a file-edit rule is its own kind; move this rule under path_rules
removed-scalar-command = { $at }: removed: the scalar form is gone; write match.command as a list, e.g. [go, test]
# Rust's own (ruling L5): Go's yaml.v3 reads such text in another radix.
not-an-integer = { $at }: not a decimal integer: { $text } (write seconds in decimal, with no leading zero)

## Expanding @submodules.

# Go's ExpandSubmodules refusal, a submodule path that is no glob.
expand-submodules = expand @submodules: invalid glob: { $pattern }
