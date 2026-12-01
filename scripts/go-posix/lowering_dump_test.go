// The Go side of the Rust ltk's POSIX lowering fixtures (S3): Go ltk's own
// shell frontend, laid into internal/ltk/frontend/shell with `go test
// -overlay` by scripts/go-ltk-fixtures.sh (so the Go checkout is not
// written), lowering every case of posix-frontend's fixtures/lowering.jsonl
// in each POSIX dialect under a fixed environment and recording Go's IR, or
// that it refused the case.
//
//	GO_LOWERING_CASES posix-frontend's fixtures/lowering.jsonl: one
//	                  {"src": ..., "from": [...]} a line
//	GO_LOWERING_OUT   where lowering.jsonl is written
//
// The environment is the spike's (spike/oracle), plus "HOME root", which
// mvdan's expander reads for `~root` before it asks the system, so no
// lookup of this machine's users is recorded.
package shell

import (
	"bufio"
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"testing"

	"github.com/ctxloom/ctxloom/internal/ltk/ir"
)

var dumpEnv = map[string]string{
	"HOME":             "/home/u",
	"SUBCMD":           "test",
	"LTK_TEST_PROGRAM": "git",
	"PATH":             "/usr/bin",
	"HOME root":        "/root",
}

func dumpScript(s *ir.Script) []any {
	ps := []any{}
	for _, p := range s.Pipelines {
		cs := []any{}
		for _, c := range p.Commands {
			argv := c.Argv
			if argv == nil {
				argv = []string{}
			}
			m := map[string]any{"argv": argv}
			if len(c.Assignments) > 0 {
				as := [][2]string{}
				for _, a := range c.Assignments {
					as = append(as, [2]string{a.Name, a.Value})
				}
				m["assigns"] = as
			}
			if len(c.Redirects) > 0 {
				rs := [][2]string{}
				for _, r := range c.Redirects {
					rs = append(rs, [2]string{r.Op, r.Target})
				}
				m["redirs"] = rs
			}
			if len(c.Nested) > 0 {
				ns := []any{}
				for _, n := range c.Nested {
					ns = append(ns, dumpScript(n))
				}
				m["nested"] = ns
			}
			if c.Background {
				m["bg"] = true
			}
			cs = append(cs, m)
		}
		ps = append(ps, map[string]any{"conn": string(p.Connector), "cmds": cs})
	}
	return ps
}

func TestDumpLowering(t *testing.T) {
	out := os.Getenv("GO_LOWERING_OUT")
	if out == "" {
		t.Skip("GO_LOWERING_OUT not set")
	}
	in, err := os.Open(os.Getenv("GO_LOWERING_CASES"))
	if err != nil {
		t.Fatal(err)
	}
	defer in.Close()
	f := &Frontend{env: dumpEnv}
	shells := []ir.Shell{ir.ShellSh, ir.ShellBash, ir.ShellZsh, ir.ShellMksh}
	var lines []byte
	scan := bufio.NewScanner(in)
	scan.Buffer(make([]byte, 1<<20), 1<<24)
	for scan.Scan() {
		var c struct {
			Src string `json:"src"`
		}
		if err := json.Unmarshal(scan.Bytes(), &c); err != nil {
			t.Fatal(err)
		}
		for _, shell := range shells {
			rec := map[string]any{"src": c.Src, "shell": string(shell)}
			s, err := f.Parse(context.Background(), shell, c.Src)
			if err != nil {
				rec["ok"] = false
				rec["error"] = err.Error()
			} else {
				rec["ok"] = true
				rec["ir"] = dumpScript(s)
			}
			line, err := json.Marshal(rec)
			if err != nil {
				t.Fatal(err)
			}
			lines = append(append(lines, line...), '\n')
		}
	}
	if err := scan.Err(); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(out, "lowering.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}
}
