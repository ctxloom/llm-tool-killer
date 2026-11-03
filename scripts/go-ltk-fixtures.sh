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
#       args and Go's exit code, stdout and stderr. Help is left out: its
#       text is cobra's layout.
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

# Each case's words, separated by `|`.
cases=(
    'version|--format|json' 'version' 'version|--format|text' 'version|--format|yaml'
    'version|--format=yaml' 'version|--format|toml' 'version|--format|markdown'
    'version|--format|md' 'version|--format|JSON' 'version|--format| json '
    'version|--format|text|--format|json' '--format|text|version' 'version|extra'
    'version|extra|--format|text' 'version|--format|bogus' 'version|--format'
    'version|--json' 'version|-z' 'version|-v' 'version|--version'
    '--version' '-v' 'bogus' '--bogus' '-z'
    'loadout|--format|json' 'loadout|--format|text' 'loadout|--format|toml'
    'loadout|--format|YAML' 'loadout|--format|bogus' 'loadout|--format'
    'loadout|--json' 'loadout|--json|--format|json' 'loadout|--format|json|--json'
)
: > "$work/surface.jsonl"
for case in "${cases[@]}"; do
    IFS='|' read -ra words <<< "$case"
    code=0
    run "${words[@]}" > "$work/stdout" 2> "$work/stderr" || code=$?
    args=$(printf '%s\n' "${words[@]}" | jq -R . | jq -sc .)
    jq -cn --argjson args "$args" --argjson code "$code" --rawfile stdout "$work/stdout" \
        --rawfile stderr "$work/stderr" '{args: $args, code: $code, stdout: $stdout, stderr: $stderr}' \
        >> "$work/surface.jsonl"
done

mkdir -p "$fixtures"
cp "$work/loadout.yaml.out" "$fixtures/loadout.yaml"
cp "$work/version.json.out" "$fixtures/version.json"
cp "$work/surface.jsonl" "$fixtures/surface.jsonl"
echo "go-ltk-fixtures: wrote $fixtures from $go_ltk ($(run version --format text))"
