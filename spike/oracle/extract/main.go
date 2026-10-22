// extract collects candidate shell command strings from ltk's Go tests and
// emits the reference lowering for each as JSON lines.
package main

import (
	"context"
	"encoding/json"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"os"
	"path/filepath"
	"sort"
	"strconv"
	"strings"

	"mvdan.cc/sh/v3/syntax"

	"spike/oracle/ir"
	"spike/oracle/shell"
)

var Env = map[string]string{"HOME": "/home/u", "SUBCMD": "test", "LTK_TEST_PROGRAM": "git", "PATH": "/usr/bin"}

type Out struct {
	Src  string   `json:"src"`
	From []string `json:"from"`
	Ok   bool     `json:"ok"`
	Err  string   `json:"err,omitempty"`
	IR   any      `json:"ir,omitempty"`
}

func lowerScript(s *ir.Script) any {
	var ps []any
	for _, p := range s.Pipelines {
		var cs []any
		for _, c := range p.Commands {
			m := map[string]any{"argv": nz(c.Argv)}
			if len(c.Assignments) > 0 {
				var as [][2]string
				for _, a := range c.Assignments {
					as = append(as, [2]string{a.Name, a.Value})
				}
				m["assigns"] = as
			}
			if len(c.Redirects) > 0 {
				var rs [][2]string
				for _, r := range c.Redirects {
					rs = append(rs, [2]string{r.Op, r.Target})
				}
				m["redirs"] = rs
			}
			if len(c.Nested) > 0 {
				var ns []any
				for _, n := range c.Nested {
					ns = append(ns, lowerScript(n))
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
	if ps == nil {
		ps = []any{}
	}
	return ps
}

func nz(s []string) []string {
	if s == nil {
		return []string{}
	}
	return s
}

func plausible(s string) bool {
	if s == "" || len(s) > 400 {
		return false
	}
	for _, bad := range []string{"schema_version", "rules:", "\n  ", "tool_name", "hookSpecificOutput", "%s", "%v", "%q", "%d"} {
		if strings.Contains(s, bad) {
			return false
		}
	}
	meta := strings.ContainsAny(s, "$|&;<>()`=\"'\\")
	words := len(strings.Fields(s))
	if !meta && words < 2 {
		return false
	}
	if !meta && words > 6 {
		return false // prose
	}
	return true
}

func main() {
	main := os.Args[1]
	found := map[string]map[string]bool{}
	add := func(s, from string) {
		if found[s] == nil {
			found[s] = map[string]bool{}
		}
		found[s][from] = true
	}
	for _, sub := range []string{"cmd/ltk", "internal/ltk"} {
		root := main
		filepath.Walk(filepath.Join(main, sub), func(p string, info os.FileInfo, err error) error {
			if err != nil || info.IsDir() || !strings.HasSuffix(p, "_test.go") {
				return nil
			}
			fs := token.NewFileSet()
			f, err := parser.ParseFile(fs, p, nil, 0)
			if err != nil {
				return nil
			}
			rel, _ := filepath.Rel(root, p)
			ast.Inspect(f, func(n ast.Node) bool {
				bl, ok := n.(*ast.BasicLit)
				if !ok || bl.Kind != token.STRING {
					return true
				}
				s, err := strconv.Unquote(bl.Value)
				if err != nil {
					return true
				}
				// JSON hook payloads: pull out tool_input.command.
				if strings.Contains(s, `"command"`) {
					var m map[string]any
					if json.Unmarshal([]byte(s), &m) == nil {
						if ti, ok := m["tool_input"].(map[string]any); ok {
							if c, ok := ti["command"].(string); ok {
								add(c, rel)
							}
						}
					}
					return true
				}
				if plausible(s) {
					add(s, rel)
				}
				return true
			})
			return nil
		})
	}
	for _, s := range supplement {
		add(s, "spike/supplement")
	}
	var srcs []string
	for s := range found {
		// Keep only what the reference bash parser accepts as a shell program,
		// plus everything from the shell frontend's own tests (errors included).
		_, perr := syntax.NewParser(syntax.Variant(syntax.LangBash)).Parse(strings.NewReader(s), "")
		fromShell := false
		for f := range found[s] {
			if strings.Contains(f, "frontend/shell/") || strings.HasPrefix(f, "spike/") {
				fromShell = true
			}
		}
		if perr == nil || fromShell {
			srcs = append(srcs, s)
		}
	}
	sort.Strings(srcs)
	enc := json.NewEncoder(os.Stdout)
	enc.SetEscapeHTML(false)
	for _, s := range srcs {
		var from []string
		for f := range found[s] {
			from = append(from, f)
		}
		sort.Strings(from)
		sc, err := shell.NewWithEnv(Env).Parse(context.Background(), ir.ShellBash, s)
		o := Out{Src: s, From: from, Ok: err == nil}
		if err != nil {
			o.Err = err.Error()
		} else {
			o.IR = lowerScript(sc)
		}
		if err := enc.Encode(o); err != nil {
			fmt.Fprintln(os.Stderr, err)
		}
	}
}
