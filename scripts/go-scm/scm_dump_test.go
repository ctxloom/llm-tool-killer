// The Go side of the Rust ltk's .gitmodules fixtures (S2): Go ltk's own scm
// package, laid into internal/ltk/scm with `go test -overlay` by
// scripts/go-ltk-fixtures.sh (so the Go checkout is not written), reading
// each .gitmodules case and recording the submodule paths Go reads from it.
//
//	GO_SCM_CASES a directory of <name>.gitmodules cases
//	GO_SCM_OUT   where gitmodules.jsonl is written
package scm

import (
	"encoding/json"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"testing"
)

func TestDumpGitmodules(t *testing.T) {
	out := os.Getenv("GO_SCM_OUT")
	if out == "" {
		t.Skip("GO_SCM_OUT not set")
	}
	names, err := filepath.Glob(filepath.Join(os.Getenv("GO_SCM_CASES"), "*.gitmodules"))
	if err != nil {
		t.Fatal(err)
	}
	sort.Strings(names)
	var lines []byte
	for _, name := range names {
		data, err := os.ReadFile(name)
		if err != nil {
			t.Fatal(err)
		}
		paths := parseSubmodulePaths(string(data))
		if paths == nil {
			paths = []string{}
		}
		line, err := json.Marshal(map[string]any{
			"name":  strings.TrimSuffix(filepath.Base(name), ".gitmodules"),
			"paths": paths,
		})
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "gitmodules.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}
}
