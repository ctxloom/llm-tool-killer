"""Client for ltk_ast.so: one-shot (a bash process per parse) and served
(one long-lived `ltk_ast -s` co-process speaking length-prefixed frames).
The command text only ever travels as bytes on a pipe."""
import json
import os
import subprocess

HERE = os.path.dirname(os.path.abspath(__file__))
SO = os.path.join(HERE, "..", "bash-builtin", "ltk_ast.so")
ENV = {"PATH": "/usr/bin:/bin", "LC_ALL": "C.UTF-8"}
# The wrapper is fixed text; the .so path is $1. extglob matches mvdan's
# LangBash, which always accepts @(..) and friends.
WRAP = 'enable -f "$1" ltk_ast || exit 3; shopt -s extglob; ltk_ast "${@:2}"'


def argv(*extra):
    return ["/bin/bash", "--norc", "--noprofile", "-c", WRAP, "ltk_ast", os.path.abspath(SO), *extra]


def once(src: bytes, env_extra=None):
    env = dict(ENV, **(env_extra or {}))
    p = subprocess.run(argv(), input=src, capture_output=True, env=env, timeout=60)
    if p.returncode != 0 or not p.stdout:
        return {"ok": False, "error": f"bash exited {p.returncode}", "stderr": p.stderr.decode(errors="replace")[-300:]}
    return json.loads(p.stdout)


class Server:
    def __init__(self, env_extra=None):
        env = dict(ENV, **(env_extra or {}))
        self.p = subprocess.Popen(argv("-s"), stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env)

    def parse(self, src: bytes):
        self.p.stdin.write(b"%d\n" % len(src) + src)
        self.p.stdin.flush()
        line = self.p.stdout.readline()
        if not line:
            raise RuntimeError(f"server died: {self.p.poll()}")
        return json.loads(line)

    def close(self):
        self.p.stdin.close()
        return self.p.wait()
