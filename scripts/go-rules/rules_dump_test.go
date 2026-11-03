// The Go side of the Rust ltk's rule-language fixtures: Go ltk's own rules
// package, laid into internal/ltk/rules with `go test -overlay` by
// scripts/go-ltk-fixtures.sh (so the Go checkout is not written), reading
// each config case and each pattern and recording what Go makes of it.
//
//	GO_RULES_CONFIGS  a directory of <name>.yaml config cases
//	GO_RULES_PATTERNS a JSON file {"patterns": [...], "elements": [...]}
//	GO_RULES_OUT      where configs.jsonl and patterns.jsonl are written
package rules

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"testing"

	"github.com/ctxloom/ctxloom/internal/shared/schemaver"
)

// sentinels names every error the verdicts can carry, in errors.Is order.
var sentinels = []struct {
	name string
	err  error
}{
	{"missing-id", ErrMissingID},
	{"duplicate-id", ErrDuplicateID},
	{"invalid-action", ErrInvalidAction},
	{"invalid-mode", ErrInvalidMode},
	{"no-conditions", ErrNoConditions},
	{"invalid-shell", ErrInvalidShell},
	{"invalid-glob", ErrInvalidGlob},
	{"empty-pattern", ErrEmptyPattern},
	{"invalid-pattern", ErrInvalidPattern},
	{"option-in-command", ErrOptionInCommand},
	{"args-on-allow", ErrArgsOnAllow},
	{"invalid-alignment", ErrInvalidAlignment},
	{"alignment-for-action", ErrAlignmentForAction},
	{"alignment-needs-command", ErrAlignmentNeedsCommand},
	{"deny-unexplained", ErrDenyUnexplained},
	{"confirm-needs-window", ErrConfirmNeedsWindow},
	{"delay-not-below-window", ErrDelayNotBelowWindow},
	{"confirm-window-too-long", ErrConfirmWindowTooLong},
	{"removed-field", ErrRemovedField},
	{"too-new", schemaver.ErrNewer},
	{"too-old", schemaver.ErrTooOld},
	{"unreadable-version", schemaver.ErrUnreadable},
}

func sentinelOf(err error) string {
	for _, s := range sentinels {
		if errors.Is(err, s.err) {
			return s.name
		}
	}
	return ""
}

type refusal struct {
	Kind     string `json:"kind"`
	List     string `json:"list,omitempty"`
	Index    *int   `json:"index,omitempty"`
	ID       string `json:"id,omitempty"`
	Field    string `json:"field,omitempty"`
	Sentinel string `json:"sentinel,omitempty"`
	Message  string `json:"message"`
}

type confirm struct {
	Window int `json:"window_seconds"`
	Delay  int `json:"delay_seconds"`
}

type base struct {
	ID      string   `json:"id"`
	Action  Action   `json:"action"`
	Mode    Mode     `json:"mode"`
	Message string   `json:"message"`
	Suggest string   `json:"suggest"`
	Confirm *confirm `json:"confirm"`
}

func dumpBase(r RuleBase, d Defaults) base {
	b := base{ID: r.ID, Action: r.action(), Mode: r.mode(), Message: r.Message, Suggest: r.Suggest}
	if ok, w, delay := r.confirmPolicy(d); ok {
		b.Confirm = &confirm{Window: w, Delay: delay}
	}
	return b
}

func sources(ps []Pattern) []string {
	out := make([]string, len(ps))
	for i, p := range ps {
		out[i] = p.String()
	}
	return out
}

// dump is a config's meaning: what every field resolves to.
func dump(c *Config) any {
	type commandMatch struct {
		Command      []string   `json:"command"`
		Align        Alignment  `json:"align"`
		ArgsAny      []string   `json:"args_any"`
		ArgsAll      []string   `json:"args_all"`
		Unless       []string   `json:"unless"`
		Backgrounded bool       `json:"backgrounded"`
		Shells       []string   `json:"shells"`
	}
	type commandRule struct {
		base
		Match commandMatch `json:"match"`
	}
	type pathRule struct {
		base
		Path []string `json:"path"`
	}
	rules := []commandRule{}
	for _, r := range c.Rules {
		shells := []string{}
		for _, s := range r.Match.Shells {
			shells = append(shells, string(s))
		}
		rules = append(rules, commandRule{dumpBase(r.RuleBase, c.Defaults), commandMatch{
			Command: sources(r.Match.Command), Align: r.alignment(), ArgsAny: sources(r.Match.ArgsAny),
			ArgsAll: sources(r.Match.ArgsAll), Unless: sources(r.Match.Unless),
			Backgrounded: r.Match.Backgrounded, Shells: shells,
		}})
	}
	paths := []pathRule{}
	for _, r := range c.PathRules {
		p := append([]string{}, r.Match.Path...)
		paths = append(paths, pathRule{dumpBase(r.RuleBase, c.Defaults), p})
	}
	return map[string]any{
		"defaults": map[string]any{
			"shell":                 string(c.Defaults.Shell),
			"on_parse_error":        c.Defaults.OnParseError,
			"repeat_window_seconds": c.Defaults.RepeatWindowSeconds,
			"repeat_delay_seconds":  c.Defaults.RepeatDelaySeconds,
		},
		"rules":      rules,
		"path_rules": paths,
	}
}

func verdict(data []byte) map[string]any {
	cfg, err := Parse(data)
	if err == nil {
		return map[string]any{"accepted": true, "config": dump(cfg)}
	}
	r := refusal{Sentinel: sentinelOf(err), Message: err.Error()}
	var re *RuleError
	switch {
	case errors.As(err, &re):
		r.Kind, r.List, r.ID, r.Field = "rule", re.List, re.RuleID, re.Field
		r.Index = &re.Index
	case strings.HasPrefix(r.Message, "defaults."):
		r.Kind, r.Field = "defaults", strings.TrimPrefix(strings.SplitN(r.Message, ":", 2)[0], "defaults.")
	case r.Sentinel != "":
		r.Kind = "version"
	case strings.HasPrefix(r.Message, "parse config: "):
		r.Kind = "decode"
	default:
		r.Kind = "other"
	}
	return map[string]any{"accepted": false, "refusal": r}
}

func TestDumpRules(t *testing.T) {
	out := os.Getenv("GO_RULES_OUT")
	if out == "" {
		t.Skip("GO_RULES_OUT not set")
	}
	names, err := filepath.Glob(filepath.Join(os.Getenv("GO_RULES_CONFIGS"), "*.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	sort.Strings(names)
	var lines []byte
	// Every pattern of an accepted config joins the pattern corpus.
	fromConfigs := map[string]bool{}
	for _, name := range names {
		data, err := os.ReadFile(name)
		if err != nil {
			t.Fatal(err)
		}
		v := verdict(data)
		v["name"] = strings.TrimSuffix(filepath.Base(name), ".yaml")
		if cfg, err := Parse(data); err == nil {
			for _, r := range cfg.Rules {
				for _, ps := range [][]Pattern{r.Match.Command, r.Match.ArgsAny, r.Match.ArgsAll, r.Match.Unless} {
					for _, p := range ps {
						fromConfigs[p.String()] = true
					}
				}
			}
		}
		line, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "configs.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}

	raw, err := os.ReadFile(os.Getenv("GO_RULES_PATTERNS"))
	if err != nil {
		t.Fatal(err)
	}
	var in struct {
		Patterns []string `json:"patterns"`
		Elements []string `json:"elements"`
	}
	if err := json.Unmarshal(raw, &in); err != nil {
		t.Fatal(err)
	}
	seen := map[string]bool{}
	all := []string{}
	for _, src := range in.Patterns {
		if !seen[src] {
			seen[src] = true
			all = append(all, src)
		}
	}
	extra := []string{}
	for src := range fromConfigs {
		if !seen[src] {
			extra = append(extra, src)
		}
	}
	sort.Strings(extra)
	all = append(all, extra...)
	lines = nil
	for _, src := range all {
		p := Pattern{src: src}
		v := map[string]any{"pattern": src}
		if err := p.compile(); err != nil {
			v["refused"] = map[string]string{"sentinel": sentinelOf(err), "message": err.Error()}
		} else {
			matched := []int{}
			for i, e := range in.Elements {
				if p.MatchString(e) {
					matched = append(matched, i)
				}
			}
			v["leads_with_option"] = p.leadsWithOption()
			v["matches"] = matched
		}
		line, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		lines = append(append(lines, line...), '\n')
	}
	if err := os.WriteFile(filepath.Join(out, "patterns.jsonl"), lines, 0o644); err != nil {
		t.Fatal(err)
	}
}
