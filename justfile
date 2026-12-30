# The git-hook gates and their recipes (fmt, fmt-check, fmt-staged, test,
# test-staged, mutants-push, mutants-staged, mutants-all, lint-deps,
# secrets-scan-staged and the `_run` machinery and extractors) are
# gates/gates.just, imported below, copied from ctxloom's (L2); this
# file gives them ltk's parameters and keeps its own recipes (`build`,
# `lint`, `install`).
# cargo-deny's duplicate-version warnings stay in target/logs/lint-deps.log,
# not silenced in deny.toml.

TOP := `git rev-parse --show-toplevel`

import 'gates/gates.just'
import 'gates/os-gates.just'
import 'gates/fixture-gates.just'
# Cross-project dependency automation (repin, land, pins-check): the shared
# dev module of rust-support's tools/dev, linked as .dev (gitignored;
# `tools/dev/install.sh` in a rust-support checkout). Optional: absent in a
# clone or CI without the sibling.
mod? dev '.dev'

# The staged tree is a sibling of the checkout, not under target/: cargo
# reads .cargo/config.toml from every parent directory, so under the checkout
# it would pick up a local override and gate it instead of the commit's
# pinned dependencies.
staged_tree := "../.{name}.staged"

# No feature is turned on by what a commit changes.
feature_rules := ""
features_prepare := ""

# Where this machine's checkout of rust-support's templates/clippy-disallowed.toml
# is, the canonical OS and filesystem list `lint-clippy-sync` compares
# clippy.toml with. RUST_SUPPORT_TEMPLATE names it elsewhere.
clippy_template := env("RUST_SUPPORT_TEMPLATE", TOP + "/../rust-support/templates/clippy-disallowed.toml")

# No judge of a red commit, and no narrowing of the pre-commit test run.
red_judge := ""
staged_tests_filter := ""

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

# The mutation run's memory cap (gates/memory-cap.sh): a systemd user scope
# with MemoryMax and MemorySwapMax, OOMPolicy=continue. MUTANTS_MEMORY_MAX=none
# opts out, said in the run's log.
mutants_memory_max := env("MUTANTS_MEMORY_MAX", "8G")
mutants_swap_max := env("MUTANTS_SWAP_MAX", "2G")
# The test gates' memory cap, the same scope; the whole-workspace runs also
# take the machine-wide test lock (gates/tests-lock.sh). TESTS_MEMORY_MAX=none
# opts out.
tests_memory_max := env("TESTS_MEMORY_MAX", "16G")
tests_swap_max := env("TESTS_SWAP_MAX", "2G")
# Cherenkov is run once per family, each with its own config: ltk has one.
mutation_families := ""
# The cargo arguments `check-windows` (gates/os-gates.just) compiles for a
# Windows target.
windows_packages := "-p guard-cli -p ltk"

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

# Where `just install` puts the Rust ltk (ruling L11): a cargo root of its
# own, the binary in <root>/bin, which the owner puts FIRST on PATH, ahead
# of the Go ltk (~/go/bin): the hook runs whatever `ltk` is first on PATH.
# LTK_RS_ROOT overrides it.
install_root := env("LTK_RS_ROOT", home_directory() / ".local/share/ltk-rs")

# Build and install the ltk binary into `install_root`.
#
# On Linux the program installed is the static one (musl, built by
# cargo-zigbuild, whose zig supplies the C toolchain), so the one program runs
# on the machine and in any container image, whatever libc it has: the machine
# needs zig, cargo-zigbuild and `rustup target add <arch>-unknown-linux-musl`.
# `scripts/static-binary-check.sh` refuses it first if it names an interpreter
# or a shared library. Other systems build and install as cargo does.
musl_target := arch() + "-unknown-linux-musl"
target_dir := env("CARGO_TARGET_DIR", TOP / "target")

[linux]
[no-exit-message]
install:
    cargo zigbuild --release --locked --target {{musl_target}} --manifest-path {{TOP}}/crates/root/bin/ltk/Cargo.toml
    {{TOP}}/scripts/static-binary-check.sh {{target_dir}}/{{musl_target}}/release/ltk
    install -D -m 0755 {{target_dir}}/{{musl_target}}/release/ltk {{install_root}}/bin/ltk
    @echo "ok   install ({{install_root}}/bin/ltk, static {{musl_target}}; it must come first on PATH)"

[macos]
[windows]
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

# No tracked Cargo.toml or .cargo/*.toml holds a dependency path outside the
# repository, and no .cargo/config.toml is tracked (scripts/path-deps-check.sh):
# it judges the staged index. Local sibling checkouts go in the gitignored
# .cargo/local-pins.toml (`cargo local-pins`).
[group('check')]
[doc("No dependency path reaches outside the repository")]
[no-exit-message]
lint-path-deps:
    @just --justfile {{TOP}}/justfile _run path-deps staged path-deps {{TOP}}/scripts/path-deps-check.sh {{TOP}}
