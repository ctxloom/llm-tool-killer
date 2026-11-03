#!/usr/bin/env bash
# Rewrite the fixtures that hold Go ltk's companion contract, from the
# installed Go ltk (GO_LTK, default ~/go/bin/ltk; 0.7.0 when first made):
#
#   crates/adapters/driving/guard-cli/fixtures/go/loadout.yaml
#       `ltk loadout --format yaml`, the loadout document
#   crates/adapters/driving/guard-cli/fixtures/go/version.json
#       `ltk version --format json`, the boot probe's answer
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
mkdir -p "$fixtures"
cp "$work/loadout.yaml.out" "$fixtures/loadout.yaml"
cp "$work/version.json.out" "$fixtures/version.json"
cp "$work/surface.jsonl" "$fixtures/surface.jsonl"
echo "go-ltk-fixtures: wrote $fixtures from $go_ltk ($(run version --format text))"
