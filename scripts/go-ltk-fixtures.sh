#!/usr/bin/env bash
# Rewrite the fixtures that hold Go ltk's companion contract, from the
# installed Go ltk (GO_LTK, default ~/go/bin/ltk; 0.7.0 when first made):
#
#   crates/adapters/driving/guard-cli/fixtures/go/loadout.yaml
#       `ltk loadout --format yaml`, the loadout document
#   crates/adapters/driving/guard-cli/fixtures/go/version.json
#       `ltk version --format json`, the boot probe's answer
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

mkdir -p "$fixtures"
cp "$work/loadout.yaml.out" "$fixtures/loadout.yaml"
cp "$work/version.json.out" "$fixtures/version.json"
echo "go-ltk-fixtures: wrote $fixtures from $go_ltk ($(run version --format text))"
