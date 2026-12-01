#!/usr/bin/env bash
# Record Go ltk's `check` answers (S5) into
#   crates/root/bin/ltk/fixtures/go/check.jsonl
# one line per (config, command): Go's exit code, stdout in json and in
# text, and stderr, for every command of fixtures/check/commands.jsonl under
# every config of fixtures/check/configs, and under no config. The installed
# Go ltk (GO_LTK, default ~/go/bin/ltk) is only RUN, never changed. The
# environment is cleared (SHELL unset: bash), the working directory a fresh
# directory under /tmp with no repository above it.
set -euo pipefail
top=$(git rev-parse --show-toplevel)
go_ltk=${GO_LTK:-$HOME/go/bin/ltk}
bin=$top/crates/root/bin/ltk
exec python3 -I - "$go_ltk" "$bin" <<'PY'
import json, os, subprocess, sys, tempfile
go_ltk, bin_dir = sys.argv[1], sys.argv[2]
commands = [json.loads(l) for l in open(f"{bin_dir}/fixtures/check/commands.jsonl")]
configs = sorted(os.listdir(f"{bin_dir}/fixtures/check/configs"))
env = {"PATH": "/usr/bin:/bin", "HOME": "/nonexistent"}
out = open(f"{bin_dir}/fixtures/go/check.jsonl", "w")
with tempfile.TemporaryDirectory(dir="/tmp") as work:
    for config in [None] + configs:
        for case in commands:
            args = ["check", "--command", case["command"]]
            if config:
                args += ["--config", f"{bin_dir}/fixtures/check/configs/{config}"]
            if "shell" in case:
                args += ["--shell", case["shell"]]
            run = {}
            for fmt in ("json", "text"):
                p = subprocess.run([go_ltk, *args, "--format", fmt], cwd=work, env=env,
                                   capture_output=True, text=True)
                run[fmt] = p
            j, t = run["json"], run["text"]
            out.write(json.dumps({
                "config": config, "id": case["id"], "command": case["command"],
                "shell": case.get("shell"), "needs": case.get("needs"),
                "code": j.returncode, "json": j.stdout, "text": t.stdout,
                "stderr": j.stderr.replace(work, "<dir>"),
            }, ensure_ascii=False) + "\n")
PY
