#!/usr/bin/env bash
# Rewrite the fixtures that hold Go ltk's companion contract, from the
# installed Go ltk (GO_LTK, default ~/go/bin/ltk; 0.7.0 when first made):
#
#   crates/adapters/driving/guard-cli/fixtures/go/loadout.yaml
#       `ltk loadout --format yaml`, the loadout document
#   crates/adapters/driving/guard-cli/fixtures/go/version.json
#       `ltk version --format json`, the boot probe's answer
#   crates/adapters/driven/rules-config/fixtures/go/configs.jsonl
#       Go's verdict on each config case of rules-config's fixtures/configs:
#       accepted, with what every field resolves to, or refused, with the
#       RuleError's list, index, id and field and the sentinel (S1)
#   crates/adapters/driven/rules-config/fixtures/go/no-config-note.txt
#       the note on stderr when no config is found
#   crates/core/domain/command-rules/fixtures/go/patterns.jsonl
#       Go's verdict on each pattern of command-rules' fixtures/patterns.json
#       and of every accepted config case: refused (the sentinel), or its
#       literal-prefix option check and the elements it matches
#   crates/core/domain/command-rules/fixtures/go/decisions.jsonl
#       Go's decision on every command and path case of command-rules'
#       fixtures/matcher.json, under each of its configs and each config
#       case Go accepts (S2)
#   crates/core/domain/command-rules/fixtures/go/submodules.jsonl
#       @submodules expanded over each set of submodule paths there
#   crates/core/domain/command-rules/fixtures/go/globs.jsonl
#       doublestar's verdict on every (glob, path) of fixtures/globs.json,
#       and each glob's as a path rule's pattern
#   crates/adapters/driven/gitmodules/fixtures/go/gitmodules.jsonl
#       the submodule paths Go reads from each .gitmodules case of
#       gitmodules' fixtures/gitmodules
#   crates/adapters/driven/posix-frontend/fixtures/go/lowering.jsonl
#       Go's IR for every case of posix-frontend's fixtures/lowering.jsonl
#       in each POSIX dialect (sh, bash, zsh, mksh), or its refusal (S3)
#   crates/adapters/driving/guard-cli/fixtures/go/surface.jsonl
#       the S0 surface Rust ltk keeps parity with (the owner's ruling,
#       2026-11-02: "parity with golang version"): one line per case, its
#       args and Go's exit code, stdout and stderr, help included.
#
# The parity tests compare the loadout the Rust ltk prints with this, byte
# for byte, after applying the owner's reviewed corrections
# (guard-cli's fixtures/reviewed.rs, ruling L10), which this leaves alone.
# Go ltk runs in a temporary directory that is its HOME and its working
# directory, so no config of this machine's is read and nothing is written
# outside it.
# crates/adapters/driven/pwsh-frontend/fixtures/go/parse-script.ps1
#       the PowerShell program Go ltk's pwsh frontend parses with, byte for
#       byte (its `parseScript` constant), extracted from Go's source.
# The rule-language and matcher fixtures come from Go's own code:
# scripts/go-rules/*_test.go, laid into the Go checkout's
# internal/ltk/rules, scripts/go-scm/scm_dump_test.go into its
# internal/ltk/scm and scripts/go-posix/lowering_dump_test.go into its
# internal/ltk/frontend/shell, with `go test -overlay`, so the checkout is not
# written. GO_CTXLOOM names that checkout (default ~/workspace/ctxloom/
# ctxloom/main); Go's build cache and temporary files go under TMPDIR, and
# the module cache is only read (GOFLAGS=-mod=readonly, GOPROXY=off).
set -euo pipefail

top=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
go_ltk=${GO_LTK:-$HOME/go/bin/ltk}
fixtures=$top/crates/adapters/driving/guard-cli/fixtures/go

if [ ! -x "$go_ltk" ]; then
    echo "go-ltk-fixtures: no Go ltk at $go_ltk (set GO_LTK)" >&2
    exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

run() { (cd "$work" && env -i PATH="$PATH" HOME="$work" "$go_ltk" "$@"); }
run loadout --format yaml > "$work/loadout.yaml.out"
run version --format json > "$work/version.json.out"
# The note when no config is found (in the empty working directory).
run check --command true --format text > /dev/null 2> "$work/no-config-note.txt"

# Each case's words, one JSON array a line, so a word may hold anything:
# a quote, a tab, a newline. The help is recorded too: it is cobra's
# layout, which the Rust ltk reproduces (crates/adapters/driving/guard-cli,
# src/help.rs) over its own commands.
: > "$work/surface.jsonl"
while IFS= read -r case; do
    [ -n "$case" ] || continue
    mapfile -d '' words < <(jq -j '.[] + "\u0000"' <<< "$case")
    code=0
    run "${words[@]}" > "$work/stdout" 2> "$work/stderr" || code=$?
    jq -cn --argjson args "$case" --argjson code "$code" --rawfile stdout "$work/stdout" \
        --rawfile stderr "$work/stderr" '{args: $args, code: $code, stdout: $stdout, stderr: $stderr}' \
        >> "$work/surface.jsonl"
done <<'CASES'
["version","--format","json"]
["version"]
["version","--format","text"]
["version","--format","yaml"]
["version","--format=yaml"]
["version","--format","toml"]
["version","--format","markdown"]
["version","--format","md"]
["version","--format","JSON"]
["version","--format"," json "]
["version","--format","text","--format","json"]
["--format","text","version"]
["version","extra"]
["version","extra","--format","text"]
["version","--format","bogus"]
["version","--format"]
["version","--json"]
["version","-z"]
["version","-v"]
["version","--version"]
["--version"]
["-v"]
["bogus"]
["--bogus"]
["-z"]
["loadout","--format","json"]
["loadout","--format","text"]
["loadout","--format","toml"]
["loadout","--format","YAML"]
["loadout","--format","bogus"]
["loadout","--format"]
["loadout","--json"]
["loadout","--json","--format","json"]
["loadout","--format","json","--json"]
["--format","json","--bogus"]
["--format","yaml","--bogus"]
["--format","toml","--bogus"]
["--format","text","--bogus"]
["--format","markdown","--bogus"]
["--format","md","--bogus"]
["--format","JSON","--bogus"]
["--format","yml","--bogus"]
["--format"," json ","--bogus"]
["--format","","--bogus"]
["--format","json","--format","text","--bogus"]
["--format=json","--bogus"]
["--format","json=","--bogus"]
["--format","json","version","--bogus"]
["version","--format","json","--bogus"]
["version","--bogus","--format","json"]
["--format","json","-z"]
["--format","yaml","-zq"]
["--format","toml","version","--format"]
["--format","json","version","--format"]
["--format","yaml","version","-z"]
["--format","json","bogus"]
["--format","json","loadout","--bogus"]
["loadout","--format","json","--bogus"]
["--format","json","version","--format","bogus"]
["--format","yaml","--a\"b"]
["--format","yaml","--a'b"]
["--format","toml","--a'b"]
["--format","toml","--a\"b"]
["--format","json","--<&>"]
["--format","json","--a\"b\\c"]
["--format","json","--a\tb"]
["--format","yaml","--a\tb"]
["--format","toml","--a\tb"]
["--format","yaml","--a\nb"]
["--format","json","--a\nb"]
["--format","toml","--a\nb"]
["--format","yaml","--é"]
["--format","toml","--é"]
["--format","yaml","-é"]
["--format","json","-é"]
["--format","yaml","-'"]
["--format","yaml","--a b"]
["--format","yaml","--a "]
["--format","yaml","--a #b"]
["--format","yaml","-- "]
["--format","json","-- "]
["--format","yaml","--=x"]
["--format","yaml","--a\rb"]
["--format","yaml","-- b"]
["--format","yaml","--a\n"]
["--format","yaml","--a\n\n"]
["--format","yaml","--a\n b"]
["--format","yaml","--a \nb"]
["--format","yaml","--a\u0085b"]
["--format","yaml","--a\u0001b"]
["--format","json","--a\u0001b\u007f"]
["--format","toml","--a\u0001b\u007f"]
["--format","json","--a\u0008\u000c"]
["--format","json","--help=x"]
["--format","toml","---x"]
["-zq"]
["version","-zq"]
["-hz"]
["-vz"]
["version","-hz"]
["-z=1"]
["--=x"]
["---x"]
["--help=x"]
["--help=false"]
["--version=false"]
["-h=false"]
["-test.v"]
["--format=","version"]
["version","--format="]
["version","--format",""]
["version","--format"," "]
["version","--format","yml"]
["version","--format","txt"]
["--format","yml","version"]
["--format","TXT","version"]
["version","--format","a\"b"]
["version","--format","a\tb"]
["version","--format","é"]
["version","--format","\u0001"]
["version","--format","a\\b"]
["version","--format"," "]
["version","--format"," "]
["version","--format","😀"]
["loadout","--format","a\"b"]
["loadout","--format","a\tb"]
["loadout","--format",""]
["loadout","--format","yml"]
["a\"b"]
["é"]
["verson"]
["lodout"]
["Version"]
["load"]
["v"]
["hlp"]
["x"]
["vers","--format","json"]
["bogus","--format","json"]
["--help"]
["-h"]
["help"]
[]
["--format","json"]
["help","version"]
["help","loadout"]
["help","help"]
["help","bogus"]
["help","bogus","x"]
["help","a`b"]
["help","a\tb"]
["version","--help"]
["version","-h","extra"]
["loadout","-h"]
["loadout","--help"]
["help","version","extra"]
["-h","version"]
["--help","version"]
["-v","version"]
["--format","json","--help"]
["version","-h","--bogus"]
["help","-z"]
["help","-h"]
["--","version"]
["--bogus","version"]
["version","--","--bogus"]
["--format","json","-v"]
["--version","x"]
["-hv"]
["-vh"]
["--format","json","help","bogus"]
["-","version"]
["","version"]
["version",""]
CASES
go_checkout=${GO_CTXLOOM:-$HOME/workspace/ctxloom/ctxloom/main}
rules_fixtures=$top/crates/adapters/driven/rules-config/fixtures
patterns_fixtures=$top/crates/core/domain/command-rules/fixtures
if [ ! -d "$go_checkout/internal/ltk/rules" ]; then
    echo "go-ltk-fixtures: no Go ctxloom checkout at $go_checkout (set GO_CTXLOOM)" >&2
    exit 1
fi
gitmodules_fixtures=$top/crates/adapters/driven/gitmodules/fixtures
posix_fixtures=$top/crates/adapters/driven/posix-frontend/fixtures
printf '{"Replace":{"%s":"%s","%s":"%s","%s":"%s","%s":"%s"}}' \
    "$go_checkout/internal/ltk/rules/zz_rules_dump_test.go" "$top/scripts/go-rules/rules_dump_test.go" \
    "$go_checkout/internal/ltk/rules/zz_matcher_dump_test.go" "$top/scripts/go-rules/matcher_dump_test.go" \
    "$go_checkout/internal/ltk/scm/zz_scm_dump_test.go" "$top/scripts/go-scm/scm_dump_test.go" \
    "$go_checkout/internal/ltk/frontend/shell/zz_lowering_dump_test.go" "$top/scripts/go-posix/lowering_dump_test.go" \
    > "$work/overlay.json"
mkdir "$work/rules" "$work/scm" "$work/posix" "$work/gocache"
(cd "$go_checkout" && GOCACHE=$work/gocache GOTMPDIR=$work GOFLAGS=-mod=readonly GOPROXY=off \
    GO_RULES_CONFIGS=$rules_fixtures/configs GO_RULES_PATTERNS=$patterns_fixtures/patterns.json \
    GO_MATCHER_CASES=$patterns_fixtures/matcher.json GO_GLOB_CASES=$patterns_fixtures/globs.json \
    GO_RULES_OUT=$work/rules GO_SCM_CASES=$gitmodules_fixtures/gitmodules GO_SCM_OUT=$work/scm \
    GO_LOWERING_CASES=$posix_fixtures/lowering.jsonl GO_LOWERING_OUT=$work/posix \
    go test -count=1 -overlay "$work/overlay.json" \
    -run '^(TestDumpRules|TestDumpMatcher|TestDumpGitmodules|TestDumpLowering)$' \
    ./internal/ltk/rules/ ./internal/ltk/scm/ ./internal/ltk/frontend/shell/ \
    > "$work/go-test.log" 2>&1) || { cat "$work/go-test.log" >&2; exit 1; }
mkdir -p "$rules_fixtures/go" "$patterns_fixtures/go" "$gitmodules_fixtures/go" "$posix_fixtures/go"
cp "$work/rules/configs.jsonl" "$rules_fixtures/go/configs.jsonl"
cp "$work/rules/patterns.jsonl" "$patterns_fixtures/go/patterns.jsonl"
cp "$work/rules/decisions.jsonl" "$work/rules/submodules.jsonl" "$work/rules/globs.jsonl" "$patterns_fixtures/go/"
cp "$work/scm/gitmodules.jsonl" "$gitmodules_fixtures/go/gitmodules.jsonl"
cp "$work/posix/lowering.jsonl" "$posix_fixtures/go/lowering.jsonl"
cp "$work/no-config-note.txt" "$rules_fixtures/go/no-config-note.txt"
# Go's raw string: the line after the opening backtick up to the one holding
# the closing backtick alone, the first line break included.
pwsh_fixtures=$top/crates/adapters/driven/pwsh-frontend/fixtures/go
mkdir -p "$pwsh_fixtures"
awk '/^const parseScript = `$/ { found = 1; print ""; next } found && $0 == "`" { exit } found { print }' \
    "$go_checkout/internal/ltk/frontend/pwsh/pwsh.go" > "$pwsh_fixtures/parse-script.ps1"

mkdir -p "$fixtures"
cp "$work/loadout.yaml.out" "$fixtures/loadout.yaml"
cp "$work/version.json.out" "$fixtures/version.json"
cp "$work/surface.jsonl" "$fixtures/surface.jsonl"
echo "go-ltk-fixtures: wrote $fixtures from $go_ltk ($(run version --format text))"
echo "go-ltk-fixtures: wrote $rules_fixtures/go, $patterns_fixtures/go, $gitmodules_fixtures/go and $posix_fixtures/go from $go_checkout ($(git -C "$go_checkout" rev-parse --short HEAD))"
