#!/usr/bin/env python3
"""Record Go ltk 0.7's `manage install|uninstall` on a corpus of cases.

    GO_LTK=/path/to/ltk python3 -I scripts/go-ltk-manage-fixtures.py

writes crates/adapters/driven/claude-settings/fixtures/go/manage.jsonl: one
line per case, the case's inputs (its files, its steps) and Go's exit code,
stdout and stderr for each step, and the files left behind.

Every case runs in a temporary directory of its own: the project is
<dir>/proj (the working directory) and HOME is <dir>/home, so no settings
file, rules file or lock of this machine's is read or written. Go's own
paths are written back as {dir} so the cases do not depend on where they ran.
The state under <dir>/home/.ctxloom (Go's settings lock, which the Rust ltk
does not take yet) is recorded like any other file.
"""

import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile

TOP = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(
    TOP,
    "crates/adapters/driven/claude-settings/fixtures/go/manage.jsonl",
)
GO_LTK = os.environ.get("GO_LTK", "")

CLAUDE = ".claude/settings.json"
HOOK = "ltk evaluate"
MATCHER = "Bash|PowerShell|Edit|Write|MultiEdit|NotebookEdit"


def entry(matcher, *commands):
    return {
        "matcher": matcher,
        "hooks": [{"type": "command", "command": c} for c in commands],
    }


def pre(*entries):
    return json.dumps({"hooks": {"PreToolUse": list(entries)}})


# Settings documents, as text, by name. None is "no such file".
SETTINGS = {
    "absent": None,
    "empty": "",
    "blank": "  \n\t\n",
    "object": "{}",
    "unrelated": '{"model": "opus", "env": {"A": "1"}}',
    "unsorted-keys": '{"z": 1, "a": {"y": 1, "b": 2}, "m": [{"q": 1, "p": 2}]}',
    "big-int": '{"n": 1234567890123456789, "m": -9223372036854775809}',
    "floats": '{"a": 1.0, "b": 1e1000, "c": -0, "d": 1.50, "e": 1E5, "f": 0.1e-2}',
    "html": '{"s": "<a href=\\"x\\">&amp;</a>", "k<>&": 1}',
    "separators": '{"s": "a\\u2028b\\u2029c"}',
    "controls": '{"s": "\\b\\f\\n\\r\\t\\u0001\\u007f\\u001f"}',
    "unicode": '{"s": "é\U0001f600", "é": 1}',
    "escaped-unicode": '{"s": "\\u00e9\\ud83d\\ude00", "slash": "a\\/b"}',
    "empty-containers": '{"a": {}, "b": [], "c": null, "d": true, "e": false}',
    "other-event": json.dumps(
        {"hooks": {"PostToolUse": [entry("Bash", "echo done")]}}
    ),
    "installed": pre(entry(MATCHER, HOOK)),
    "installed-old-matcher": pre(entry("Bash", HOOK)),
    "installed-beside-another": pre(entry(MATCHER, "other", HOOK)),
    "installed-twice": pre(entry("Bash", HOOK), entry(MATCHER, HOOK)),
    "only-others": pre(entry("Bash", "other")),
    "mixed-entries": pre(entry("Bash", "other"), entry(MATCHER, HOOK), entry("X", "y")),
    "hooks-not-object": '{"hooks": 1}',
    "hooks-null": '{"hooks": null}',
    "hooks-array": '{"hooks": []}',
    "pretooluse-object": '{"hooks": {"PreToolUse": {}}}',
    "pretooluse-null": '{"hooks": {"PreToolUse": null}}',
    "pretooluse-string": '{"hooks": {"PreToolUse": "x"}}',
    "entry-not-object": '{"hooks": {"PreToolUse": ["x", 3, null]}}',
    "entry-hooks-not-array": '{"hooks": {"PreToolUse": [{"matcher": "A", "hooks": 1}]}}',
    "inner-not-object": '{"hooks": {"PreToolUse": [{"matcher": "A", "hooks": ["x", 1]}]}}',
    "empty-pretooluse": '{"hooks": {"PreToolUse": []}, "other": 1}',
    "empty-hooks": '{"hooks": {}}',
    "matcher-not-string": '{"hooks": {"PreToolUse": [{"matcher": 5, "hooks": [{"type": "command", "command": "ltk evaluate"}]}]}}',
    "invalid-json": "{",
    "invalid-trailing-comma": '{"a": 1,}',
    "top-array": "[]",
    "top-null": "null",
    "top-string": '"x"',
    "top-number": "3",
    "trailing-garbage": "{} x",
    "trailing-second-value": '{"a": 1}{"b": 2}',
    "duplicate-keys": '{"a": 1, "a": 2}',
    "bom": "﻿{}",
    "crlf": '{\r\n  "a": 1\r\n}\r\n',
    "lone-surrogate": '{"s": "\\ud800"}',
    "invalid-utf8-escape": '{"s": "\\x"}',
}

OPS = {
    "install": ["manage", "install"],
    "install-print": ["manage", "install", "--print"],
    "uninstall": ["manage", "uninstall"],
    "uninstall-print": ["manage", "uninstall", "--print"],
}


def case(name, steps, files=None, dirs=None, modes=None):
    return {
        "name": name,
        "steps": steps,
        "files": files or {},
        "dirs": dirs or [],
        "modes": modes or {},
    }


def settings_files(text):
    return {} if text is None else {CLAUDE: text}


def cases():
    out = []
    base = ["--engine", "claude-code", "--config", ""]
    for sname, text in SETTINGS.items():
        for oname, op in OPS.items():
            out.append(
                case(
                    f"settings/{sname}/{oname}",
                    [op + base],
                    settings_files(text),
                    [".claude"],
                )
            )
    # install then uninstall, and install twice
    out.append(case("roundtrip/install-uninstall", [["manage", "install"] + base, ["manage", "uninstall"] + base], {}, [".claude"]))
    out.append(case("roundtrip/install-twice", [["manage", "install"] + base] * 2, {}, [".claude"]))
    out.append(case("roundtrip/uninstall-twice", [["manage", "uninstall"] + base] * 2, settings_files(SETTINGS["installed"]), [".claude"]))
    out.append(case("roundtrip/unrelated-kept", [["manage", "install"] + base, ["manage", "uninstall"] + base], settings_files(SETTINGS["unrelated"]), [".claude"]))
    # The settings file's mode is kept; a new one is 0644.
    out.append(case("mode/kept-0600", [["manage", "install"] + base], settings_files("{}"), [".claude"], {CLAUDE: 0o600}))
    out.append(case("mode/new-file", [["manage", "install"] + base], {}, [".claude"]))
    out.append(case("mode/new-dir", [["manage", "install", "--engine", "claude-code", "--config", ""]], {}, []))

    # --bin
    for label, bin_ in [
        ("default", None), ("path", "/usr/local/bin/ltk"), ("spaced", "my ltk"),
        ("empty", ""), ("blank", "  "), ("tab", "\t"), ("quoted", "'ltk'"),
    ]:
        args = ["--engine", "claude-code", "--config", ""] + ([] if bin_ is None else ["--bin", bin_])
        for op in ("install", "uninstall"):
            out.append(case(f"bin/{label}/{op}", [["manage", op] + args], settings_files(pre(entry(MATCHER, (bin_ if bin_ is not None else "ltk") + " evaluate"))), [".claude"]))
    # --config as it is quoted into the hook command (print: no scaffold)
    for label, config in [
        ("plain", ".ltk/config.yaml"), ("space", "a b.yaml"), ("dquote", 'x"y.yaml'),
        ("dollar", "$HOME/x.yaml"), ("backtick", "a`b.yaml"), ("backslash", "a\\b.yaml"),
        ("unicode", "é.yaml"), ("semicolon", "a;b.yaml"), ("tilde", "~/x.yaml"),
        ("safe-chars", "A-z_0.9/~x.yaml"), ("absolute", "/abs/c.yaml"), ("newline", "a\nb.yaml"),
        ("single", "a'b.yaml"),
    ]:
        for op in ("install-print", "uninstall-print"):
            out.append(case(f"config/{label}/{op}", [OPS[op] + ["--engine", "claude-code", "--config", config]], settings_files(SETTINGS["installed"]), [".claude"]))
        out.append(case(f"config/{label}/uninstall-matches", [["manage", "uninstall", "--engine", "claude-code", "--config", config]], {}, [".claude"]))
    # --global drops a relative --config and says so; an absolute one stays
    for label, config, extra in [
        ("relative", ".ltk/config.yaml", []), ("absolute", "/abs/c.yaml", []),
        ("empty", "", []), ("default", None, []),
    ]:
        args = ["--engine", "claude-code", "--global"] + ([] if config is None else ["--config", config])
        for op in ("install-print", "uninstall-print", "uninstall"):
            hsettings = {"home/.claude/settings.json": SETTINGS["installed"]}
            out.append(case(f"global/{label}/{op}", [OPS[op][:2] + args + OPS[op][2:]], hsettings, ["home/.claude"]))
        out.append(case(f"global/{label}/install-keeps-others", [["manage", "install"] + args], {"home/.claude/settings.json": SETTINGS["unrelated"]}, ["home/.claude"]))
    # --settings overrides the engine's path; --engine and detection
    out.append(case("settings-flag/relative", [["manage", "install", "--engine", "claude-code", "--config", "", "--settings", "custom/s.json"]], {}, []))
    out.append(case("settings-flag/absolute", [["manage", "install", "--engine", "claude-code", "--config", "", "--settings", "{dir}/elsewhere/s.json"]], {}, []))
    out.append(case("settings-flag/with-global", [["manage", "install", "--engine", "claude-code", "--config", "", "--global", "--settings", "x.json"]], {}, []))
    out.append(case("engine/unknown", [["manage", "install", "--engine", "bogus", "--config", ""]], {}, [".claude"]))
    out.append(case("engine/case-sensitive", [["manage", "install", "--engine", "Claude-Code", "--config", ""]], {}, [".claude"]))
    out.append(case("engine/detected", [["manage", "install", "--config", ""]], {}, [".claude"]))
    out.append(case("engine/none-detected", [["manage", "install", "--config", ""]], {}, []))
    out.append(case("engine/claude-is-a-file", [["manage", "install", "--config", ""]], {".claude": "x"}, []))
    out.append(case("engine/none-detected-uninstall", [["manage", "uninstall", "--config", ""]], {}, []))
    out.append(case("engine/global-needs-no-detection", [["manage", "install", "--global", "--config", "", "--print"]], {}, ["home"]))
    out.append(case("engine/global-no-home-claude", [["manage", "install", "--engine", "claude-code", "--global", "--config", ""]], {}, ["home"]))
    out.append(case("args/extra-word", [["manage", "install", "extra"]], {}, [".claude"]))
    out.append(case("args/unknown-flag", [["manage", "install", "--bogus"]], {}, [".claude"]))
    out.append(case("args/no-subcommand", [["manage"]], {}, []))
    out.append(case("args/bad-subcommand", [["manage", "bogus"]], {}, []))
    out.append(case("args/help-install", [["manage", "install", "--help"]], {}, []))
    out.append(case("args/help-uninstall", [["manage", "uninstall", "--help"]], {}, []))
    out.append(case("args/help-manage", [["manage", "--help"]], {}, []))

    # the scaffold (the default config path, the project's)
    cfg = ".ltk/config.yaml"
    flags = ["--engine", "claude-code"]
    out.append(case("scaffold/new-defaults", [["manage", "install"] + flags], {}, [".claude"]))
    out.append(case("scaffold/new-empty", [["manage", "install", "--no-default-rules"] + flags], {}, [".claude"]))
    out.append(case("scaffold/kept", [["manage", "install"] + flags], {cfg: "rules: []\n"}, [".claude"], {cfg: 0o600}))
    out.append(case("scaffold/kept-with-no-default-rules", [["manage", "install", "--no-default-rules"] + flags], {cfg: "rules: []\n"}, [".claude"]))
    out.append(case("scaffold/force-0644", [["manage", "install", "--force"] + flags], {cfg: "rules: []\n"}, [".claude"]))
    out.append(case("scaffold/force-0600", [["manage", "install", "--force"] + flags], {cfg: "rules: []\n"}, [".claude"], {cfg: 0o600}))
    out.append(case("scaffold/force-0400", [["manage", "install", "--force"] + flags], {cfg: "rules: []\n"}, [".claude"], {cfg: 0o400}))
    out.append(case("scaffold/force-empty", [["manage", "install", "--force"] + flags], {cfg: ""}, [".claude"]))
    out.append(case("scaffold/force-empty-rules", [["manage", "install", "--force", "--no-default-rules"] + flags], {cfg: "x: 1\n"}, [".claude"]))
    out.append(case("scaffold/force-no-existing", [["manage", "install", "--force"] + flags], {}, [".claude"]))
    out.append(case("scaffold/force-over-old-backup", [["manage", "install", "--force"] + flags], {cfg: "new\n", cfg + ".bak": "old backup\n"}, [".claude"]))
    out.append(case("scaffold/force-twice", [["manage", "install", "--force"] + flags] * 2, {cfg: "first\n"}, [".claude"]))
    out.append(case("scaffold/print-writes-nothing", [["manage", "install", "--print"] + flags], {}, [".claude"]))
    out.append(case("scaffold/print-force-writes-nothing", [["manage", "install", "--print", "--force"] + flags], {cfg: "keep\n"}, [".claude"]))
    out.append(case("scaffold/custom-path", [["manage", "install", "--config", "rules/deep/my.yaml"] + flags], {}, [".claude"]))
    out.append(case("scaffold/parent-is-a-file", [["manage", "install"] + flags], {".ltk": "x"}, [".claude"]))
    out.append(case("scaffold/path-is-a-dir", [["manage", "install"] + flags], {}, [".claude", ".ltk/config.yaml"]))
    out.append(case("scaffold/path-is-a-dir-force", [["manage", "install", "--force"] + flags], {}, [".claude", ".ltk/config.yaml"]))
    out.append(case("scaffold/global-relative-still-scaffolds", [["manage", "install", "--global"] + flags], {}, ["home"]))
    out.append(case("scaffold/absolute-config", [["manage", "install", "--config", "{dir}/abs/c.yaml"] + flags], {}, [".claude"]))
    out.append(case("scaffold/settings-error-after-scaffold", [["manage", "install"] + flags], {CLAUDE: "{"}, [".claude"]))
    out.append(case("scaffold/uninstall-never-scaffolds", [["manage", "uninstall"] + flags], {CLAUDE: SETTINGS["installed"]}, []))
    return out


def tree(root):
    files, dirs = {}, []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames.sort()
        rel = os.path.relpath(dirpath, root)
        if rel != ".":
            dirs.append(rel)
        for name in sorted(filenames):
            path = os.path.join(dirpath, name)
            r = os.path.relpath(path, root)
            mode = stat.S_IMODE(os.lstat(path).st_mode)
            if os.path.islink(path):
                files[r] = {"link": os.readlink(path)}
                continue
            data = open(path, "rb").read()
            try:
                text = data.decode("utf-8")
            except UnicodeDecodeError:
                text = None
            files[r] = {"text": text, "mode": mode}
    return files, dirs


def run_case(c):
    work = tempfile.mkdtemp(prefix="ltk-manage-")
    work = os.path.realpath(work)
    try:
        proj, home = os.path.join(work, "proj"), os.path.join(work, "home")
        os.makedirs(proj)
        os.makedirs(home)
        sub = lambda s: s.replace("{dir}", work)
        # A path under home/ is relative to the case's directory, any other
        # to the project.
        place = lambda rel: os.path.join(work if rel.startswith("home") else proj, rel)
        for d in c["dirs"]:
            os.makedirs(place(d), exist_ok=True)
        for rel, text in c["files"].items():
            path = place(rel)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as f:
                f.write(text.encode("utf-8", "surrogatepass"))
            os.chmod(path, 0o644)
        for rel, mode in c["modes"].items():
            os.chmod(place(rel), mode)
        results = []
        for args in c["steps"]:
            env = {"PATH": "/usr/bin:/bin", "HOME": home}
            p = subprocess.run(
                [GO_LTK] + [sub(a) for a in args],
                cwd=proj,
                env=env,
                capture_output=True,
                timeout=60,
            )
            norm = lambda b: b.decode("utf-8", "replace").replace(work, "{dir}")
            results.append(
                {"args": args, "exit": p.returncode, "stdout": norm(p.stdout), "stderr": norm(p.stderr)}
            )
        files, dirs = tree(work)
        for r in list(files):
            if "text" in files[r] and files[r]["text"] is not None:
                files[r]["text"] = files[r]["text"].replace(work, "{dir}")
        return {**c, "results": results, "after": {"files": files, "dirs": dirs}}
    finally:
        # Files made read-only by a case must be writable to be removed.
        for dirpath, dirnames, filenames in os.walk(work):
            os.chmod(dirpath, 0o755)
            for n in filenames:
                try:
                    os.chmod(os.path.join(dirpath, n), 0o644)
                except OSError:
                    pass
        shutil.rmtree(work, ignore_errors=True)


def main():
    if not GO_LTK or not os.access(GO_LTK, os.X_OK):
        sys.exit("go-ltk-manage-fixtures: set GO_LTK to the Go ltk binary")
    os.umask(0o022)
    recorded = [run_case(c) for c in cases()]
    names = [c["name"] for c in recorded]
    assert len(names) == len(set(names)), "duplicate case names"
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with open(OUT, "w") as f:
        for c in recorded:
            f.write(json.dumps(c, ensure_ascii=False, sort_keys=True) + "\n")
    print(f"recorded {len(recorded)} cases in {OUT}")


if __name__ == "__main__":
    main()
