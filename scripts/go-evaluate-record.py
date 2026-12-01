"""Record Go ltk's `evaluate` on a corpus of hook payloads (S6).

Runs the Go binary (GO_LTK, default /home/babbitt/go/bin/ltk), READ-ONLY as
the oracle, in a fresh temporary project for each case, and writes one line
of crates/adapters/driving/guard-cli/fixtures/go/evaluate.jsonl for it: the
tree it ran in, its arguments and environment, and for each step the stdin
it was given and the stdout, stderr and exit code Go answered, then the
state file confirm-by-repeat left (if any).

Time is the one thing a recording cannot pin, so it is written as tokens:

- in a case's files, `<now+K>` / `<now-K>` is the unix second the case
  started, plus or minus K, at the time it runs (so a seeded band is live,
  or expired, whenever it is read);
- in the recorded state file, a number is written back as `<now+K>`;
- the temporary directory's path is `{root}` wherever it shows.

A case whose run crossed a second boundary is run again, so a recorded
`wait Ns more` is never one second short. Nothing here writes outside the
temporary directories, and nothing installs the Rust ltk.

    python3 -I scripts/go-evaluate-record.py
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

TOP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(
    TOP, "crates/adapters/driving/guard-cli/fixtures/go/evaluate.jsonl"
)
GO_LTK = os.environ.get("GO_LTK", "/home/babbitt/go/bin/ltk")

CONFIG = """schema_version: 1
defaults:
  repeat_window_seconds: 30
rules:
  - id: no-force-push
    message: "no force pushes <ever> & \\"never\\""
    suggest: "git push --force-with-lease"
    match: {command: [git, push], args_all: ["--force"]}
  - id: go-test
    message: "use the task runner"
    suggest: "just test"
    match: {command: [go, test]}
  - id: careful-rm
    message: "careful with rm"
    mode: confirm
    window_seconds: 30
    match: {command: [rm], args_any: ["-rf"]}
  - id: slow-dd
    message: "dd is slow to confirm"
    mode: confirm
    window_seconds: 30
    delay_seconds: 20
    match: {command: [dd]}
  - id: no-sudo
    message: "no sudo"
    match: {command: [sudo]}
  - id: tiny-window
    message: "tiny window"
    mode: confirm
    window_seconds: 1
    match: {command: [tinycmd]}
path_rules:
  - id: no-vendor
    message: "no vendor edits"
    suggest: "edit upstream"
    match: {path: ["vendor/"]}
  - id: docs-frozen
    message: "docs are frozen"
    mode: confirm
    window_seconds: 30
    match: {path: ["docs/**"]}
"""

DENY_PARSE_CONFIG = """schema_version: 1
defaults:
  on_parse_error: deny
rules:
  - id: go-test
    message: "use the task runner"
    match: {command: [go, test]}
"""

SUBMODULES_CONFIG = """schema_version: 1
path_rules:
  - id: no-submodule-edits
    message: "edit it in its own repository"
    match: {path: ["@submodules"]}
"""

HOSTILE_CONFIG = (
    "schema_version: 1\nrules:\n  - id: hostile\n    match: { command: [git, push] }\n"
    '    message: "bad \\u00e9 byte, ctrl \\u0001\\u0002 <tag> & more \\u2028 sep"\n'
)

ZSH_CONFIG = """schema_version: 1
defaults:
  shell: zsh
rules:
  - id: no-force-push
    message: "no force pushes"
    match: {command: [git, push], args_all: ["--force"]}
"""

BASH = lambda c: json.dumps({"tool_name": "Bash", "tool_input": {"command": c}})
EDIT = lambda p, tool="Edit": json.dumps(
    {"tool_name": tool, "tool_input": {"file_path": p, "old_string": "a", "new_string": "b"}}
)

CASES = []


def case(name, stdin=None, files=None, args=None, steps=None, cwd=".", dirs=None,
         env=None, retry_on_boundary=True):
    CASES.append({
        "name": name,
        "files": files if files is not None else {".ltk/config.yaml": CONFIG},
        "dirs": dirs or [],
        "cwd": cwd,
        "args": args or [],
        "env": env or {},
        "steps": steps if steps is not None else [stdin],
    })


# ---- ordinary decisions -------------------------------------------------
case("allow-bash", BASH("git status"))
case("deny-bash", BASH("git push --force origin main"))
case("deny-bash-suggest-and-html", BASH("git push --force"))
case("deny-go-test", BASH("go test ./..."))
case("deny-in-pipeline", BASH("echo hi | go test ./..."))
case("deny-in-subshell", BASH("(cd x && go test)"))
case("deny-in-substitution", BASH("echo $(go test)"))
case("allow-empty-command", BASH(""))
case("allow-whitespace-command", BASH("   \n  "))
case("deny-trimmed-command", BASH("  \n go test \n"))
case("deny-sudo-inviolate", BASH("sudo ls"))
case("deny-unicode-command-allow", BASH("echo café ☃"))
case("deny-multiline", BASH("echo a\ngo test\n"))
case("deny-powershell-tool", json.dumps({"tool_name": "PowerShell", "tool_input": {"command": "go test ./..."}}), env=None)
case("allow-powershell-tool", json.dumps({"tool_name": "PowerShell", "tool_input": {"command": "Get-ChildItem"}}))
case("deny-env-prefix-wrapper", BASH("env FOO=1 go test"))
case("deny-timeout-wrapper", BASH("timeout 5 go test"))
case("deny-bash-c-wrapper", BASH("bash -c 'go test ./...'"))
case("deny-eval-wrapper", BASH("eval go test"))
case("deny-nested-bash-c", BASH("bash -c \"bash -c 'go test'\""))
case("deny-depth-truncated", BASH("bash -c \"" * 1 + "bash -c \\\"bash -c \\\\\\\"bash -c \\\\\\\\\\\\\\\"bash -c \\\\\\\\\\\\\\\\\\\\\\\\\\\\\\\"bash -c 'go test'\\\\\\\\\\\\\\\\\\\\\\\\\\\\\\\"\\\\\\\\\\\\\\\"\\\\\\\"\\\"\""))
case("allow-wrapper-of-allowed", BASH("bash -c 'git status'"))
case("deny-xargs-wrapper", BASH("echo x | xargs go test"))
case("deny-cmd-c-wrapper", BASH("cmd /c go test"))

# ---- file edits ---------------------------------------------------------
case("deny-edit-vendor", EDIT("vendor/x.go"))
case("deny-write-vendor", EDIT("vendor/y.go", "Write"))
case("deny-multiedit-vendor", EDIT("vendor/z.go", "MultiEdit"))
case("allow-edit-src", EDIT("src/main.go"))
case("deny-notebook-edit", json.dumps({"tool_name": "NotebookEdit", "tool_input": {"notebook_path": "vendor/n.ipynb", "new_source": "x"}}))
case("allow-notebook-edit", json.dumps({"tool_name": "NotebookEdit", "tool_input": {"notebook_path": "src/n.ipynb"}}))
case("deny-edit-nested-vendor", EDIT("a/b/vendor/x.go"))
case("apply-patch-one-file-denied", json.dumps({"tool_name": "apply_patch", "tool_input": {"patchText": "*** Begin Patch\n*** Update File: vendor/x.go\n@@\n-a\n+b\n*** End Patch"}}))
case("apply-patch-one-file-allowed", json.dumps({"tool_name": "apply_patch", "tool_input": {"patchText": "*** Begin Patch\n*** Add File: src/new.go\n+x\n*** End Patch"}}))
case("apply-patch-zero-files", json.dumps({"tool_name": "apply_patch", "tool_input": {"patchText": "*** Begin Patch\n*** End Patch"}}))
case("apply-patch-two-files", json.dumps({"tool_name": "apply_patch", "tool_input": {"patchText": "*** Begin Patch\n*** Update File: a.go\n@@\n-a\n+b\n*** Delete File: vendor/b.go\n*** End Patch"}}))
case("apply-patch-no-text", json.dumps({"tool_name": "apply_patch", "tool_input": {}}))
case("apply-patch-trailing-space-path", json.dumps({"tool_name": "apply_patch", "tool_input": {"patchText": "*** Update File: vendor/x.go   \n@@\n"}}))
case("ungated-unknown-tool", json.dumps({"tool_name": "SmartEdit", "tool_input": {"target_path": "/repo/VERSION", "new_content": "9.9.9"}}))
case("ungated-unknown-tool-with-command", json.dumps({"tool_name": "Weird", "tool_input": {"command": "go test"}}))
case("ungated-empty-tool-name", json.dumps({"tool_input": {"command": "git status"}}))
case("ungated-lowercase-bash", json.dumps({"tool_name": "bash", "tool_input": {"command": "go test"}}))

# ---- the payload's shape --------------------------------------------------
case("payload-case-insensitive-keys", json.dumps({"TOOL_NAME": "Bash", "Tool_Input": {"COMMAND": "go test"}}))
case("payload-extra-fields", json.dumps({"session_id": "s", "cwd": "/p", "hook_event_name": "PreToolUse", "tool_name": "Bash", "tool_input": {"command": "go test", "workdir": "/p", "timeout": 5}, "tool_use_id": "t"}))
case("payload-null-document", "null")
case("payload-empty-object", "{}")
case("payload-null-tool-input", '{"tool_name":"Bash","tool_input":null}')
case("payload-null-command", '{"tool_name":"Bash","tool_input":{"command":null}}')
case("payload-duplicate-keys-last-wins", '{"tool_name":"Bash","tool_input":{"command":"git status","command":"go test"}}')
case("payload-file-path-wins-over-command", json.dumps({"tool_name": "Edit", "tool_input": {"command": "go test", "file_path": "src/a.go"}}))
case("payload-notebook-path-fallback", json.dumps({"tool_name": "Edit", "tool_input": {"file_path": "", "notebook_path": "vendor/n.ipynb"}}))
case("payload-leading-bom", "﻿" + BASH("go test"))
case("payload-whitespace-around", "  \n" + BASH("go test") + "\n\n")
case("payload-trailing-newline", BASH("go test") + "\n")

# Third-party detail (Go's JSON decoder's words) ride in these reasons.
case("payload-not-json", "not json")
case("payload-empty", "")
case("payload-truncated", '{"tool_name":"Bash","tool_input":{"command":"go')
case("payload-array", "[]")
case("payload-string", '"x"')
case("payload-number", "5")
case("payload-tool-name-number", '{"tool_name":5,"tool_input":{}}')
case("payload-command-number", '{"tool_name":"Bash","tool_input":{"command":5}}')
case("payload-tool-input-string", '{"tool_name":"Bash","tool_input":"git status"}')
case("payload-trailing-garbage", BASH("go test") + " x")

# ---- the arguments ----------------------------------------------------------
case("engine-unknown", BASH("git status"), args=["--engine", "no-such-engine"])
case("engine-unknown-unreadable-payload", "", args=["--engine", "opencode"])
case("engine-unknown-garbage-payload", "not json", args=["--engine", "nope"])
case("engine-claude-code-named", BASH("go test"), args=["--engine", "claude-code"])
case("engine-name-with-quote", BASH("git status"), args=["--engine", 'we"ird'])
case("shell-unknown", BASH("git status"), args=["--shell", "fish"])
case("shell-unknown-empty-is-none", BASH("go test"), args=["--shell", ""])
case("shell-known-bash", BASH("go test"), args=["--shell", "bash"])
case("shell-known-zsh", BASH("go test"), args=["--shell", "zsh"])
case("shell-known-cmd", BASH("go test"), args=["--shell", "cmd"])
case("shell-uppercase-is-unknown", BASH("go test"), args=["--shell", "BASH"])
case("shell-from-config-default", BASH("git push --force"), files={".ltk/config.yaml": ZSH_CONFIG})
case("config-named-relative", BASH("go test"), files={"custom.yaml": CONFIG}, args=["--config", "custom.yaml"])
case("config-named-missing", BASH("go test"), files={}, args=["--config", "nope.yaml"])
case("config-named-is-a-directory", BASH("go test"), files={}, dirs=["adir"], args=["--config", "adir"])
case("config-broken-yaml-key", BASH("go test"), files={".ltk/config.yaml": "schema_version: 1\nrulez:\n  - id: oops\n"})
case("config-rule-error", BASH("go test"), files={".ltk/config.yaml": "schema_version: 1\nrules:\n  - id: bad\n    message: m\n    match: {command: [git, -x]}\n"})
case("config-removed-form", BASH("go test"), files={".ltk/config.yaml": "schema_version: 1\nrules:\n  - id: old\n    message: m\n    match: {command: git}\n"})
case("config-unstamped-refused", BASH("go test"), files={".ltk/config.yaml": "rules: []\n"})
case("config-newer-schema", BASH("go test"), files={".ltk/config.yaml": "schema_version: 9\n"})
case("config-empty-file", BASH("go test"), files={".ltk/config.yaml": ""})
case("config-duplicate-ids", BASH("go test"), files={".ltk/config.yaml": "schema_version: 1\nrules:\n  - {id: a, message: m, match: {command: [x]}}\n  - {id: a, message: m, match: {command: [y]}}\n"})
case("config-hostile-message", BASH("git push"), files={".ltk/config.yaml": HOSTILE_CONFIG})
case("config-on-parse-error-deny-wrapper", BASH("bash -c 'go test'"), files={".ltk/config.yaml": DENY_PARSE_CONFIG})
case("config-on-parse-error-deny-unparseable", BASH("echo 'unterminated"), files={".ltk/config.yaml": DENY_PARSE_CONFIG})
case("allow-unparseable-on-parse-error-allow", BASH("echo 'unterminated"))
case("allow-nested-unparseable", BASH("bash -c \"echo 'oops\""))
case("config-in-parent-directory", BASH("go test"), cwd="a/b", dirs=["a/b"])
case("config-flat-legacy-name", BASH("go test"), files={".ltk.yaml": CONFIG})
case("config-gitdir-boundary-stops-search", BASH("go test"), files={".ltk/config.yaml": CONFIG}, dirs=["repo/.git", "repo/sub"], cwd="repo/sub")
case("config-gitfile-boundary-passed", BASH("go test"), files={".ltk/config.yaml": CONFIG, "repo/sub/.git": "gitdir: x\n"}, dirs=["repo/sub"], cwd="repo/sub")
case("no-config-note", BASH("go test"), files={}, dirs=[".git"])
case("no-config-note-and-unknown-tool", json.dumps({"tool_name": "Zed", "tool_input": {}}), files={}, dirs=[".git"])
case("submodules-expanded", EDIT("libs/dep/x.go"), files={".ltk/config.yaml": SUBMODULES_CONFIG, ".gitmodules": '[submodule "dep"]\n\tpath = libs/dep\n\turl = https://example.com/dep.git\n'})
case("submodules-allowed-outside", EDIT("src/x.go"), files={".ltk/config.yaml": SUBMODULES_CONFIG, ".gitmodules": '[submodule "dep"]\n\tpath = libs/dep\n\turl = u\n'})
case("submodules-no-gitmodules", EDIT("src/x.go"), files={".ltk/config.yaml": SUBMODULES_CONFIG})
case("submodules-unreadable-gitmodules", EDIT("src/x.go"), files={".ltk/config.yaml": SUBMODULES_CONFIG}, dirs=[".gitmodules"])

# ---- confirm by repeat --------------------------------------------------
RM = BASH("rm -rf build")
case("confirm-first-denial-arms", RM)
case("confirm-repeat-allows", steps=[RM, RM])
case("confirm-spent-then-arms-again", steps=[RM, RM, RM])
case("confirm-different-command-does-not-consume", steps=[RM, BASH("rm -rf other")])
case("confirm-key-is-the-trimmed-command", steps=[RM, BASH("  rm -rf build \n")])
case("confirm-delay-first-arms", BASH("dd if=a of=b"))
case("confirm-delay-repeat-too-early", steps=[BASH("dd if=a of=b"), BASH("dd if=a of=b")])
case("confirm-delay-too-early-twice-keeps-the-timer", steps=[BASH("dd if=a of=b"), BASH("dd if=a of=b"), BASH("dd if=a of=b")])
case("confirm-edit-key", steps=[EDIT("docs/a.md"), EDIT("docs/a.md")])
case("confirm-edit-first-arms", EDIT("docs/a.md"))
case("confirm-edit-other-path", steps=[EDIT("docs/a.md"), EDIT("docs/b.md")])
case("confirm-inviolate-never-arms", steps=[BASH("sudo ls"), BASH("sudo ls")])
case("confirm-inviolate-path-never-arms", steps=[EDIT("vendor/x.go"), EDIT("vendor/x.go")])
case("confirm-seeded-live-band-consumes", RM, files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"rm -rf build":{"not_before":<now-5>,"expiry":<now+25>}}}'})
case("confirm-seeded-delay-not-elapsed", BASH("dd if=a of=b"), files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"dd if=a of=b":{"not_before":<now+10>,"expiry":<now+25>}}}'})
case("confirm-seeded-expired-band-rearms", RM, files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"rm -rf build":{"not_before":<now-100>,"expiry":<now-1>}}}'})
case("confirm-seeded-unrelated-entries-kept", RM, files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"zzz":{"not_before":<now-5>,"expiry":<now+25>},"aaa":{"not_before":<now-5>,"expiry":<now+25>}}}'})
case("confirm-seeded-expired-entries-pruned-on-save", RM, files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"old":{"not_before":<now-100>,"expiry":<now-10>}}}'})
case("confirm-corrupt-state-file", RM, files={".ltk/config.yaml": CONFIG, ".ltk/state.json": '{"pending":{"rm -rf build":{"not_before":1,"expiry":'})
case("confirm-corrupt-state-then-repeat", steps=[RM, RM], files={".ltk/config.yaml": CONFIG, ".ltk/state.json": "garbage"})
case("confirm-state-next-to-config-in-parent", RM, cwd="a/b", dirs=["a/b"])
case("confirm-state-for-flat-config", RM, files={".ltk.yaml": CONFIG})
case("confirm-state-for-named-config", RM, files={"conf/rules.yaml": CONFIG}, args=["--config", "conf/rules.yaml"])
case("confirm-state-for-config-in-dot-config", RM, files={".config/llm-tool-killer.yaml": CONFIG})
case("confirm-key-with-html-chars", steps=[BASH("rm -rf a<b>&c")])
case("confirm-two-keys-sorted-in-the-state", steps=[BASH("rm -rf zzz"), BASH("rm -rf aaa"), BASH("rm -rf mmm")])
case("confirm-tiny-window-rearms", steps=[BASH("tinycmd"), BASH("tinycmd")])
case("confirm-state-dir-unwritable", RM, dirs=[".ltk/state.json"])


def seconds():
    return int(time.time())


def tokens(text, now):
    def sub(m):
        return str(now + int(m.group(1) + m.group(2)))
    return re.sub(r"<now([+-])(\d+)>", sub, text)


def untokens(state_text, now):
    def sub(m):
        return "<now%+d>" % (int(m.group(0)) - now)
    # only the two numbers of each entry
    return re.sub(r'("(?:not_before|expiry)":\s*)(-?\d+)', lambda m: m.group(1) + "<now%+d>" % (int(m.group(2)) - now), state_text)


def run_case(c):
    for attempt in range(8):
        root = tempfile.mkdtemp(prefix="ltk-eval-")
        try:
            home = tempfile.mkdtemp(prefix="ltk-home-")
            now = seconds()
            for d in c["dirs"]:
                os.makedirs(os.path.join(root, d), exist_ok=True)
            for rel, text in c["files"].items():
                path = os.path.join(root, rel)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w", encoding="utf-8", newline="") as f:
                    f.write(tokens(text, now))
            cwd = os.path.join(root, c["cwd"])
            os.makedirs(cwd, exist_ok=True)
            env = {"PATH": os.environ["PATH"], "HOME": home}
            env.update(c["env"])
            steps = []
            for stdin in c["steps"]:
                p = subprocess.run(
                    [GO_LTK, "evaluate"] + c["args"],
                    input=stdin.encode("utf-8"), cwd=cwd, env=env,
                    capture_output=True,
                )
                steps.append({
                    "stdin": stdin,
                    "stdout": p.stdout.decode("utf-8", "replace").replace(root, "{root}"),
                    "stderr": p.stderr.decode("utf-8", "replace").replace(root, "{root}"),
                    "code": p.returncode,
                })
            if seconds() != now:
                continue  # crossed a second boundary: run it again
            state_path = os.path.join(root, ".ltk/state.json")
            for rel in ("conf/.ltk/state.json", ".config/.ltk/state.json"):
                if os.path.isfile(os.path.join(root, rel)):
                    state_path = os.path.join(root, rel)
            state = None
            if os.path.isfile(state_path):
                with open(state_path, "rb") as f:
                    state = untokens(f.read().decode("utf-8"), now)
                state = {"path": os.path.relpath(state_path, root), "bytes": state}
            left = sorted(
                os.path.relpath(os.path.join(d, n), root)
                for d, _, ns in os.walk(root) for n in ns
            )
            home_left = os.listdir(home)
            return {
                "name": c["name"], "files": c["files"], "dirs": c["dirs"],
                "cwd": c["cwd"], "args": c["args"], "env": c["env"],
                "steps": steps, "state": state, "left": left,
                "home_left": home_left,
            }
        finally:
            shutil.rmtree(root, ignore_errors=True)
    sys.exit("case %s kept crossing a second boundary" % c["name"])


def main():
    names = [c["name"] for c in CASES]
    assert len(names) == len(set(names)), "duplicate case names"
    with open(OUT, "w", encoding="utf-8") as out:
        for c in CASES:
            out.write(json.dumps(run_case(c), ensure_ascii=False, sort_keys=True) + "\n")
    print("go-evaluate-record: %d cases -> %s" % (len(CASES), OUT))


if __name__ == "__main__":
    main()
