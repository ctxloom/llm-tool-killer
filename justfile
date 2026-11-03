# The git-hook gates and their recipes (fmt, fmt-check, fmt-staged, test,
# test-staged, mutants-push, mutants-staged, mutants-all, lint-deps,
# secrets-scan-staged and the `_run` machinery and extractors) are
# gates/gates.just, imported below, copied from Rust taskloom's (L2); this
# file gives them ltk's parameters and keeps its own recipes (`build`,
# `lint`, `install`).
# cargo-deny's duplicate-version warnings stay in target/logs/lint-deps.log,
# not silenced in deny.toml.

TOP := `git rev-parse --show-toplevel`

import 'gates/gates.just'

# The staged tree is a sibling of the checkout, not under target/: cargo
# reads .cargo/config.toml from every parent directory, so under the checkout
# it would pick up a local override and gate it instead of the commit's
# pinned dependencies.
staged_tree := "../.{name}.staged"

# No feature is turned on by what a commit changes.
feature_rules := ""
features_prepare := ""

# Mutation kill-rate thresholds, percent, by crate path: the one place they
# are stated. A mutant is judged by the longest prefix its file matches; one
# matching none fails the gate, so a new tier gets a threshold before it gets
# code. root/bin at 0 reports its survivors and refuses nothing: the
# composition root holds no logic, and the binary's wiring is shown by
# running it, not by unit tests.
mutation_thresholds := "crates/core/domain=90 crates/core/ports=90 crates/core/application=90 crates/adapters=90 crates/root/lib=90 crates/root/bin=0"

# Staged paths outside any crate that can change what every crate builds or
# tests (bash globs, `*` crossing `/`): one of these staged tests the whole
# workspace.
workspace_wide := "Cargo.toml Cargo.lock rust-toolchain.toml .cargo/config.toml .cargo/config"

# Build every crate. Needs access to github.com (the pinned shared crates).
[no-exit-message]
build:
    #!/usr/bin/env bash
    set -euo pipefail
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run build workspace cargo \
        cargo build "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml --workspace

# Clippy, warnings denied, including the core's purity rules
# (crates/core/clippy.toml), after `lint-os`: lefthook's `clippy` step. Clippy reads only the
# nearest clippy.toml, so the core's repeats the root's nesting threshold
# and every method the root's disallows (the file I/O the file-system seam
# holds); refuse to lint if they differ.
[no-exit-message]
lint:
    #!/usr/bin/env bash
    set -euo pipefail
    root=$(grep '^excessive-nesting-threshold' {{TOP}}/clippy.toml)
    core=$(grep '^excessive-nesting-threshold' {{TOP}}/crates/core/clippy.toml)
    if [ "$root" != "$core" ]; then
        echo "FAIL lint: clippy.toml ($root) and crates/core/clippy.toml ($core) disagree on nesting" >&2
        exit 1
    fi
    paths() { grep -o 'path = "[^"]*"' "$1" | sort -u; }
    missing=$(comm -23 <(paths {{TOP}}/clippy.toml) <(paths {{TOP}}/crates/core/clippy.toml) | tr '\n' ' ')
    if [ -n "$missing" ]; then
        echo "FAIL lint: crates/core/clippy.toml does not disallow what clippy.toml does: $missing" >&2
        exit 1
    fi
    {{TOP}}/scripts/os-cfg-check.sh
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run lint workspace cargo \
        cargo clippy "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml --workspace --all-targets -- -D warnings

# Nothing in this workspace names an operating system: that is
# angzarr-platform's os crate's alone: no cfg naming one, `cfg!(`, `std::os::`, `split_paths` or
# target-specific dependency, tests included, but the allowlist's
# (scripts/os-cfg-allow.txt). `just lint` runs it first.
[no-exit-message]
lint-os:
    @{{TOP}}/scripts/os-cfg-check.sh

# The crates over the platform crates, compiled for a Windows target but
# not run: the quick check a Linux host can make before CI's Windows runner
# builds and tests the whole workspace natively (see
# .github/workflows/ci.yml). Needs the x86_64-pc-windows-gnu target
# (`rustup target add`); no linker, since nothing is linked.
[no-exit-message]
check-windows:
    #!/usr/bin/env bash
    set -euo pipefail
    terse=(-q --message-format=short)
    [ "${VERBOSE:-}" = 1 ] && terse=()
    exec just --justfile {{TOP}}/justfile _run check-windows platform cargo \
        cargo check "${terse[@]}" --manifest-path {{TOP}}/Cargo.toml --target x86_64-pc-windows-gnu \
        -p guard-cli -p ltk --all-targets

# Where `just install` puts the Rust ltk (ruling L11): a cargo root of its
# own, the binary in <root>/bin, which the owner puts FIRST on PATH, ahead
# of the Go ltk (~/go/bin): the hook runs whatever `ltk` is first on PATH.
# LTK_RS_ROOT overrides it.
install_root := env("LTK_RS_ROOT", home_directory() / ".local/share/ltk-rs")

# Build and install the ltk binary into `install_root`.
[no-exit-message]
install:
    cargo install --locked --path {{TOP}}/crates/root/bin/ltk --root {{install_root}}
    @echo "ok   install ({{install_root}}/bin/ltk; it must come first on PATH)"

# Wire lefthook's git hooks into the repository's .git/hooks. Worktrees share
# .git/hooks, so this is once per clone, and again whenever lefthook.yml or
# gates/lefthook.yml names a hook not installed yet. Needs lefthook (1.13.6) and
# gitleaks (v8), both by `go install`; cargo-nextest, cargo-deny and
# cargo-mutants by `cargo install <name> --locked`; jq, flock, setsid, ps
# and pkill.
hooks-install:
    lefthook install

# The tests of the named crates only, by cargo-nextest (the gates' `_tests`):
# the quick loop on one crate. `just test` runs every crate's.
[no-exit-message]
test-pkg +packages:
    @just --justfile '{{TOP}}/justfile' _require-nextest test-pkg
    @just --justfile '{{TOP}}/justfile' _run test-pkg "{{packages}}" tests just --justfile '{{TOP}}/justfile' _tests {{packages}}
