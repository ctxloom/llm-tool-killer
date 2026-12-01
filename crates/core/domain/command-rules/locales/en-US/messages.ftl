# Messages for the crate's diagnostics. Each id is a code without the
# crate's name, which the build prefixes (coded_diagnostic::build); the
# variables are its args, a value already quoted where Go quotes it. The
# words are Go ltk 0.7's (internal/ltk/rules/errors.go and the RuleError's
# own), which the config reader's parity tests hold them to.

## Where a refusal is: Go's RuleError location.

at-rule = rule { $id }: { $field }
at-index = { $list }[{ $index }]: { $field }
at-defaults = defaults.{ $field }

## Why.

missing-id = { $at }: missing id
missing-id-fix = give the rule an `id:`, unique across rules and path_rules
duplicate-id = { $at }: duplicate rule id
duplicate-id-fix = rename one of the rules: an id is unique across rules and path_rules
invalid-action = { $at }: invalid action (want allow or deny): { $value }
invalid-action-fix = write `action: deny` or `action: allow`
invalid-mode = { $at }: invalid mode (want enable, confirm, or disable): { $value }
invalid-mode-fix = write `mode: enable`, `mode: confirm` or `mode: disable`
no-conditions = { $at }: match has no conditions
no-conditions-fix = give the match at least one condition: `command`, `args_any`, `args_all`, `unless`, `shells` or `backgrounded: true` (a path rule: `path`)
invalid-shell = { $at }: unknown shell { $value }
invalid-shell-fix = name a shell ltk knows: sh, bash, zsh, mksh, pwsh or cmd
invalid-glob = { $at }: invalid glob: { $pattern }
invalid-glob-fix = write a doublestar glob (`*`, `?`, `[..]`, a brace group for alternatives, `**`); a trailing `/` means the whole subtree
empty-pattern = { $at }: empty pattern
empty-pattern-fix = remove the empty entry, or write the pattern it should be
pattern-too-long = { $at }: invalid pattern: longer than { $max } bytes
pattern-too-long-fix = shorten the pattern, or split it across entries
# The detail is the regex engine's own account, not Go's regexp's.
invalid-pattern = { $at }: invalid pattern { $pattern }: { $ext_err_txt } (RE2 has no lookaround or backreferences; express a negation with unless or an allow rule above the deny)
invalid-pattern-fix = write an RE2 pattern: no lookaround and no backreferences; express a negation with `unless` or an allow rule above the deny
option-in-command = { $at }: option pattern in match.command; operands only — put options in args_all/args_any/unless: { $pattern }
option-in-command-fix = move the option into `args_all`, `args_any` or `unless`; `match.command` takes the program and its operands
args-on-allow = { $at }: args_any/args_all on an allow rule: a position-blind positive predicate widens what the allow clears; allows are purely positional (match.command), narrowed only by unless
args-on-allow-fix = move the condition into `unless`, or make the rule a deny
invalid-alignment = { $at }: invalid align (want prefix, exact, or subsequence): { $value }
invalid-alignment-fix = write `align: prefix`, `exact` or `subsequence`
alignment-for-action = { $at }: align does not suit the action: allow takes prefix or exact, deny takes subsequence: { $align } on { $action }
alignment-for-action-fix = an allow takes `prefix` or `exact`; a deny takes `subsequence`
alignment-needs-command = { $at }: align needs match.command
alignment-needs-command-fix = add `match.command`, or remove `align`
deny-unexplained = { $at }: a deny rule needs a message (or a suggest) — without one the agent is told "deny" with no reason and no alternative
deny-unexplained-fix = add a `message:` saying why, and a `suggest:` giving the alternative
confirm-needs-window = { $at }: mode confirm needs a window; set window_seconds or defaults.repeat_window_seconds
confirm-needs-window-fix = set `window_seconds:` on the rule, or `defaults.repeat_window_seconds:`
confirm-window-too-long = { $at }: confirm window exceeds the maximum of { $max } seconds: { $window }
confirm-window-too-long-fix = use a window of 30 seconds or less
delay-not-below-window = { $at }: delay_seconds must be less than the confirm window: { $delay } >= { $window }
delay-not-below-window-fix = make `delay_seconds` smaller than the window
removed-unless-arg-contains = { $at }: removed: use unless with a regex shape, e.g. unless: ['.+@.+']
removed-unless-arg-contains-fix = write `unless: ['.+@.+']`, a regex shape
removed-min-operands = { $at }: removed: append one '.*' operand pattern to match.command per required operand
removed-min-operands-fix = append one `.*` pattern to `match.command` for each operand required
removed-match-path = { $at }: removed: a file-edit rule is its own kind; move this rule under path_rules
removed-match-path-fix = move the rule under `path_rules:`
removed-scalar-command = { $at }: removed: the scalar form is gone; write match.command as a list, e.g. [go, test]
removed-scalar-command-fix = write `match.command` as a list, e.g. `[go, test]`
# Rust's own (ruling L5): Go's yaml.v3 reads such text in another radix.
not-an-integer = { $at }: not a decimal integer: { $text } (write seconds in decimal, with no leading zero)
not-an-integer-fix = write the seconds in decimal, with no leading zero: `30`, not `030`

## Expanding @submodules.

# Go's ExpandSubmodules refusal, a submodule path that is no glob.
expand-submodules = expand @submodules: invalid glob: { $pattern }
