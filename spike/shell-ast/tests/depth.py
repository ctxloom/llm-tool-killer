"""Nesting depth: for each shape, the deepest input ltk_ast parses, and what
happens past it (an error is fine; a crash must only ever kill the parsing
process, never be mistaken for a parse). Run with python3 -I.
usage: depth.py [max_depth_env]"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ltkast  # noqa: E402

SHAPES = {
    "subst": lambda n: "echo " + "$(echo " * n + "x" + ")" * n,
    "backtick": None,  # backquotes cannot nest without escaping; see bq()
    "subshell": lambda n: "( " * n + "x" + " )" * n,
    "brace": lambda n: "{ " * n + "x" + "; }" * n,
    "if": lambda n: "if a; then " * n + "x" + "; fi" * n,
    "andor": lambda n: " && ".join(["a"] * n),
    "pipe": lambda n: " | ".join(["a"] * n),
    "seq": lambda n: "; ".join(["a"] * n),
    "lines": lambda n: "\n".join(["a"] * n),
    "dquote": lambda n: "echo " + '"$(echo ' * n + "x" + ')"' * n,
    "param": lambda n: "echo " + "${a:-" * n + "x" + "}" * n,
    "procsub": lambda n: "cat " + "<(cat " * n + "x" + ")" * n,
    "cond": lambda n: "[[ " + "( " * n + "x" + " )" * n + " ]]",
    "arith": lambda n: "(( " + "(" * n + "1" + ")" * n + " ))",
}


def bq(n):
    # level k needs 2^k-1 backslashes before its backquotes
    s = "x"
    for k in range(n, 0, -1):
        q = "\\" * (2 ** (k - 1) - 1) + "`"
        s = "echo " + q + s + q
    return s


def run(src, env):
    t = time.time()
    try:
        r = ltkast.once(src.encode(), env)
    except subprocess.TimeoutExpired:
        return "timeout", time.time() - t
    dt = time.time() - t
    if r.get("ok"):
        return "ok", dt
    err = r.get("error", "")
    if err.startswith("bash exited"):
        return "CRASH " + err, dt
    return "err " + err, dt


def probe(name, mk, env):
    lo, hi = 1, None
    n = 1
    last = None
    # exponential then binary search for the largest ok depth (cap 200000)
    while True:
        res, dt = run(mk(n), env)
        if res != "ok":
            hi = n
            last = (res, dt)
            break
        lo = n
        if n >= 200000:
            return f"{name:9} ok at {n} (cap), {dt*1000:.0f} ms"
        n *= 4
    while hi - lo > max(1, lo // 50):
        mid = (lo + hi) // 2
        res, dt = run(mk(mid), env)
        if res == "ok":
            lo = mid
        else:
            hi = mid
            last = (res, dt)
    return f"{name:9} ok up to ~{lo}; at {hi}: {last[0][:70]} ({last[1]*1000:.0f} ms)"


if __name__ == "__main__":
    env = {"LTK_AST_MAX_DEPTH": sys.argv[1]} if len(sys.argv) > 1 else {}
    print("LTK_AST_MAX_DEPTH =", env.get("LTK_AST_MAX_DEPTH", "default (1000)"))
    for name, mk in SHAPES.items():
        if name == "backtick":
            mk = bq
            res = [(n, run(bq(n), env)[0]) for n in range(1, 13)]
            print(f"{'backtick':9} " + " ".join(f"{n}:{r[:12]}" for n, r in res))
            continue
        print(probe(name, mk, env), flush=True)
