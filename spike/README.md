# ltk shell-parser spike (2026-10-21)

Which Rust shell parser the ltk port stands on. Decided: **brush-parser
=0.4.0**, with three mitigations (below). Session plush-bent-theft; the
decision is recorded in the rust-rewrite plan's "ltk" section.

## What is here

- `corpus.jsonl`: 809 command strings (714 from the Go ltk's
  `cmd/ltk`/`internal/ltk` tests, 95 hand-written bash extensions and
  attack shapes), each with the Go lowering as its expected output.
- `oracle/`: the Go reference (`shell.go` + `ir.go` copied with a fixed
  environment) that produced those expectations.
- `src/lower.rs`: the Go lowering ported to Rust, with a deliberately
  minimal word expander. `src/cand_brush.rs`, `src/cand_shuck.rs`: each
  parser's AST converted into it.
- `details.jsonl`, `mutants.jsonl`, `deep.jsonl`: per-case, fuzz and
  nesting-depth results. `lockdates.txt`: every pinned version's date.
- `just corpus build run fuzz`; `just cmp '<cmd>'` compares one command
  across Go and both candidates.

## Result

brush-parser lowered 778/797 Go-accepted cases identically, 3 of the
differences the parser's own. Mitigations it needs:

1. `( ( cmd ) )` parses as arithmetic and hides `cmd` (upstream #1526):
   re-parse an arithmetic command whose body is not arithmetic, or refuse it.
2. Deep `$(` nesting overflows the stack (~10k), an abort, not a panic:
   cap the depth or parse on a large-stack thread.
3. No zsh or mksh dialect: parse those as bash or fail closed.

Runner-up shuck-parser 0.2.3 (all four dialects, cleaner AST) was ruled
out for parse bugs that hide arguments (`{"--force",}`) and accepting
input bash rejects. yash-syntax (GPL-3.0, POSIX only, panics), rable
(accepts nearly anything) and tree-sitter-bash were ruled out on parsing.

## What the parser does not settle

No Rust parser ships a non-executing expander. Decided (2026-10-22): mvdan's
`expand` is not ported; the port keeps `src/lower.rs`'s small expander,
which covers the common cases: variables from the environment and earlier
assignments, `${x:-y}`/trim/replace/substring, arithmetic, `~`, brace
expansion of literal words, default-IFS splitting, and `$( )` bodies
captured unexecuted. It already lowers every corpus case identically to Go
except the long tail, which stays out of scope: custom `IFS`, brace
expansion around substitutions, positional and special parameters,
extglob. Go ltk already lets values it cannot know expand to empty and go
unmatched (cooperative redirect, fails open), so these are not safety gaps
by its own contract.

The port also closes three gaps the Go lowering has (decided: fixed in the
Rust port only, Go left as it is): assignments in declarations
(`export X=git; $X push --force`), here-doc bodies, and array expansion
(`"${cmd[@]}"`).
