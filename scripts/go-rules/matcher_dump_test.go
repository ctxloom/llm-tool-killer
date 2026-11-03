// The Go side of the Rust ltk's matcher fixtures (S2): Go ltk's own rules
// package, laid into internal/ltk/rules with `go test -overlay` by
// scripts/go-ltk-fixtures.sh beside rules_dump_test.go, deciding every
// command and path case under every config and recording each decision.
//
//	GO_MATCHER_CASES a JSON file: configs (name -> YAML), argvs, shells,
//	                 scripts (ir.Script as JSON), paths, submodules
//	GO_GLOB_CASES    a JSON file {"globs": [...], "paths": [...]}
//	GO_RULES_CONFIGS the config cases; each one Go accepts is decided too
//	GO_RULES_OUT     where decisions.jsonl, globs.jsonl and
//	                 submodules.jsonl are written
package rules

import (
	"encoding/json"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"testing"

	"github.com/bmatcuk/doublestar/v4"

	"github.com/ctxloom/ctxloom/internal/ltk/ir"
)

type matcherCases struct {
	Configs    map[string]string `json:"configs"`
	Argvs      [][]string        `json:"argvs"`
	Shells     []ir.Shell        `json:"shells"`
	Scripts    []ir.Script       `json:"scripts"`
	Paths      []string          `json:"paths"`
	Submodules [][]string        `json:"submodules"`
}

// commandScripts is every command case in order: each argv as one
// command under each shell, then under bash with a trailing `&`; then the
// written scripts.
func (m matcherCases) commandScripts() []*ir.Script {
	var out []*ir.Script
	one := func(shell ir.Shell, argv []string, background bool) *ir.Script {
		return &ir.Script{Shell: shell, Pipelines: []ir.Pipeline{
			{Commands: []ir.SimpleCommand{{Argv: argv, Background: background}}},
		}}
	}
	for _, argv := range m.Argvs {
		for _, shell := range m.Shells {
			out = append(out, one(shell, argv, false))
		}
		out = append(out, one(ir.ShellBash, argv, true))
	}
	for i := range m.Scripts {
		out = append(out, &m.Scripts[i])
	}
	return out
}

// denial is what a deny carries, recorded once per rule.
type denial struct {
	Reason      string `json:"reason"`
	Suggest     string `json:"suggest"`
	Confirmable bool   `json:"confirmable"`
	Window      int    `json:"window_seconds"`
	Delay       int    `json:"delay_seconds"`
}

func TestDumpMatcher(t *testing.T) {
	out := os.Getenv("GO_RULES_OUT")
	if out == "" {
		t.Skip("GO_RULES_OUT not set")
	}
	raw, err := os.ReadFile(os.Getenv("GO_MATCHER_CASES"))
	if err != nil {
		t.Fatal(err)
	}
	var cases matcherCases
	if err := json.Unmarshal(raw, &cases); err != nil {
		t.Fatal(err)
	}

	// The written configs, by name, then every accepted config case.
	type named struct{ name, source, yaml string }
	var configs []named
	names := make([]string, 0, len(cases.Configs))
	for name := range cases.Configs {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		configs = append(configs, named{name, "matcher", cases.Configs[name]})
	}
	files, err := filepath.Glob(filepath.Join(os.Getenv("GO_RULES_CONFIGS"), "*.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	sort.Strings(files)
	for _, file := range files {
		data, err := os.ReadFile(file)
		if err != nil {
			t.Fatal(err)
		}
		configs = append(configs, named{strings.TrimSuffix(filepath.Base(file), ".yaml"), "configs", string(data)})
	}

	scripts := cases.commandScripts()
	var lines []byte
	for _, c := range configs {
		cfg, err := Parse([]byte(c.yaml))
		if err != nil {
			if c.source == "matcher" {
				t.Fatalf("matcher config %s: %v", c.name, err)
			}
			continue
		}
		rules := map[string]denial{}
		record := func(d Decision) *string {
			if d.Allowed {
				return nil
			}
			rules[d.RuleID] = denial{d.Reason, d.Suggest, d.Confirmable, d.ConfirmWindowSeconds, d.ConfirmDelaySeconds}
			id := d.RuleID
			return &id
		}
		commands := make([]*string, len(scripts))
		for i, s := range scripts {
			commands[i] = record(Evaluate(cfg, s))
		}
		paths := make([]*string, len(cases.Paths))
		for i, p := range cases.Paths {
			paths[i] = record(EvaluatePath(cfg, p))
		}
		line, err := json.Marshal(map[string]any{
			"config": c.name, "source": c.source, "yaml": c.yaml,
			"rules": rules, "commands": commands, "paths": paths,
		})
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "decisions.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}

	// @submodules expanded over each set of submodule paths, in a rule
	// that writes it between two other patterns.
	lines = nil
	for _, set := range cases.Submodules {
		cfg := &Config{PathRules: []PathRule{{
			RuleBase: RuleBase{ID: "s", Message: "m"},
			Match:    PathMatch{Path: []string{".gitmodules", submodulesToken, "x/"}},
		}}}
		v := map[string]any{"submodules": set}
		if err := cfg.ExpandSubmodules(set); err != nil {
			v["error"] = err.Error()
		} else {
			v["path"] = cfg.PathRules[0].Match.Path
		}
		line, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "submodules.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}

	// The glob differential: doublestar's Match over every (glob, path),
	// and the glob as a path rule's one pattern.
	raw, err = os.ReadFile(os.Getenv("GO_GLOB_CASES"))
	if err != nil {
		t.Fatal(err)
	}
	var globs struct {
		Globs []string `json:"globs"`
		Paths []string `json:"paths"`
	}
	if err := json.Unmarshal(raw, &globs); err != nil {
		t.Fatal(err)
	}
	lines = nil
	for _, g := range globs.Globs {
		var match, rule strings.Builder
		m := PathMatch{Path: []string{g}}
		for _, p := range globs.Paths {
			switch ok, err := doublestar.Match(g, p); {
			case err != nil:
				match.WriteByte('e')
			case ok:
				match.WriteByte('m')
			default:
				match.WriteByte('-')
			}
			if m.matchesPath(p) {
				rule.WriteByte('m')
			} else {
				rule.WriteByte('-')
			}
		}
		line, err := json.Marshal(map[string]any{
			"glob": g, "valid": doublestar.ValidatePattern(g), "match": match.String(), "rule": rule.String(),
		})
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "globs.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}
}
