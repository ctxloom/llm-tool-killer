"""Input safety for ltk_ast: hostile text must come back as a tree or an
error for exactly that input, never leak into the next request, never stop
the server from answering. Run with python3 -I."""
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ltkast  # noqa: E402

CASES = [
    # (input, expect "ok" | "err")
    (b"echo $(", "err"),
    (b"echo `", "err"),
    (b"echo '", "err"),
    (b'echo "', "err"),
    (b"echo ${", "err"),
    (b"}", "err"),
    (b")", "err"),
    (b"))", "err"),
    (b"fi", "err"),
    (b"done; git push --force", "err"),
    (b"} ; git push --force", "err"),
    (b") ; git push --force", "err"),
    (b"echo $(}; git push --force)", "err"),
    (b"echo $(echo ) ) git push --force", "err"),
    (b"if true; then", "err"),
    (b"case x in", "err"),
    (b"((", "err"),
    (b"[[ x", "err"),
    (b"f() {", "err"),
    (b"a |", "err"),
    (b"a &&", "err"),
    # here-doc terminators: an unterminated here-doc swallows the rest of
    # THIS input only (bash: delimited by end-of-file, a warning).
    (b"cat <<EOF\ngit push --force", "ok"),
    (b"cat <<EOF\nEOF\ngit push --force", "ok"),
    (b"cat <<'EOF'\nEOF \nEOF\ngit push --force", "ok"),
    (b"cat <<EOF; cat <<EOF2\na\nEOF\nb\nEOF2\ngit push --force", "ok"),
    (b"cat <<-EOF\n\tEOF\ngit push --force", "ok"),
    (b"echo $(cat <<EOF\n)\nEOF\n)", "ok"),
    # framing look-alikes are just data
    (b"5\nhello", "ok"),
    (b"0\n", "ok"),
    (b"echo hi\n12\ngit push --force", "ok"),
    # NUL: bash strings cannot hold one; refused, never truncated
    (b"echo a\x00; git push --force", "err"),
    (b"\x00", "err"),
    # not UTF-8
    (b"echo \xff\xfe", "ok"),
    (b"", "ok"),
    (b"#!/bin/bash\n# only a comment", "ok"),
    (b"echo a \\", "ok"),
    (b"echo \\\n git push --force", "ok"),
    (b"alias g=git\ng push --force", "ok"),
]


def summary(r):
    if r.get("ok"):
        return "ok"
    return "err"


def words(r):
    """All words of all simple commands in the tree, for leak checks."""
    out = []

    def w(x):
        if isinstance(x, dict):
            if x.get("t") == "simple":
                out.extend(v["w"] for v in x.get("words", []))
            for v in x.values():
                w(v)
        elif isinstance(x, list):
            for v in x:
                w(v)

    w(r.get("ast"))
    return out


def main():
    bad = 0
    srv = ltkast.Server()
    sentinel = b"echo sentinel"
    for src, want in CASES:
        r1 = srv.parse(src)
        r2 = srv.parse(sentinel)  # must be unaffected by the previous frame
        once = ltkast.once(src)
        got = summary(r1)
        leak = words(r2) != ["echo", "sentinel"]
        same = summary(once) == got
        flag = "" if (got == want and not leak and same) else "  <-- FAIL"
        bad += bool(flag)
        note = r1.get("error") or ",".join(words(r1))[:60]
        print(f"{got:3} (want {want}) leak={leak} once={summary(once)}: {src[:45]!r} -> {ascii(note)}{flag}")
    # -c mode: the text is an argument word, bash never re-parses it
    p = subprocess.run(ltkast.argv("-c", "x); git push --force; (y"), capture_output=True, env=ltkast.ENV)
    print("-c mode:", p.stdout.decode().strip()[:120])
    # A malformed frame header ends the server with an error line, not a parse.
    p = subprocess.run(ltkast.argv("-s"), input=b"abc\necho hi", capture_output=True, env=ltkast.ENV)
    print("bad frame:", p.stdout.decode().strip(), "rc", p.returncode)
    p = subprocess.run(ltkast.argv("-s"), input=b"100\necho hi", capture_output=True, env=ltkast.ENV)
    print("short frame:", repr(p.stdout.decode().strip()), "rc", p.returncode)
    print("server rc", srv.close(), "failures", bad)
    return bad


if __name__ == "__main__":
    sys.exit(main())
