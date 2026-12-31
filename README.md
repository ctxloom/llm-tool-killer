# ltk

ltk (llm-tool-killer), in Rust: a pre-tool hook that inspects each shell
command or file edit an agent is about to run and redirects it when a rule
in the project's `.ltk/config.yaml` matches. The port of Go ltk 0.7
(`ltk-rs-port.plan.md`), slice by slice; `spike/` holds the shell-parser
spike it started from.

`just build`, `just lint`, `just test`, `just fmt-check`, `just lint-deps`;
`just hooks-install` installs the git hooks, `just install` the binary: on Linux the static one (musl, built by cargo-zigbuild, so it runs in any container image; needs zig, cargo-zigbuild and the musl target), refused by `scripts/static-binary-check.sh` if it names an interpreter or a shared library.

## The config, for tools

`ltk config show --format json` answers the effective rules of the nearest
config (every default filled in, each rule with its index, resolved mode and
the lines it occupies); `ltk config validate --format json` lists every
problem the config holds, each with a stable code, a place and a fix. Both
answers carry `format: 1` and have a committed JSON Schema
(`crates/core/application/guard-application/schemas/`); the codes are listed
in [docs/codes.md](docs/codes.md). `validate` exits 0 when valid (or when no
config is found) and 48 when not; a failure is the error envelope
`{code, args, message, fix?}` on stderr.

## Test locks

`ltk lock <paths>` (or `ltk lock --commit <rev>` for a commit's test files)
records each reviewed test file's path and content hash, and the approving
commit, in `.ltk/locks.yaml`, which is committed on the red branch. From then
on `ltk evaluate` denies an agent's edit of a locked path (claude and
opencode), the lock record itself, and, once a lock exists, the rules files;
the message tells the agent to stop and ask the owner. `ltk unlock` is the
owner's verb: a built-in rule refuses it to an agent's shell. `ltk locks check`
exits 48 when a locked file differs or is gone, which catches shell writes the
hook cannot see: run it in the project's gate and in CI. Lockable: `*.test.rs`,
`tests/**`, `*.feature`, `gherkin_*.rs`, and `*_test.go`, `test_*.py`,
`*.test.ts`; a production file with an inline `#[cfg(test)]` module is refused.

## Licence

Licensed under either of Apache License 2.0 or BSD 3-Clause, at your
option (`LICENSE-APACHE` and `LICENSE-BSD`).
