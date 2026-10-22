# Accept/reject agreement of each candidate with mvdan and with `bash -n` over mutants.jsonl.
import json, subprocess, os, collections
here = os.path.dirname(os.path.abspath(__file__))
srcs = [json.loads(l) for l in open(here + '/mutants.jsonl')]
inp = open(here + '/mutants.jsonl', 'rb').read()
def run(cmd): return subprocess.run(cmd, input=inp, capture_output=True).stdout.decode().split()
go = run([here + '/target/oracle-accept'])
bash = []
for s in srcs:
    r = subprocess.run(['bash', '-O', 'extglob', '-n'], input=s.encode(), capture_output=True)
    bash.append('true' if r.returncode == 0 else 'false')
print(f"{len(srcs)} mutants; mvdan accepts {go.count('true')}, bash -n accepts {bash.count('true')}, mvdan==bash on {sum(a==b for a,b in zip(go,bash))}")
print(f"{'cand':<18}{'==mvdan':>9}{'==bash':>9}{'acc,bash rej':>14}{'rej,bash acc':>14}{'panic':>7}")
ex = collections.defaultdict(list)
for c in ['brush', 'shuck', 'yash', 'rable', 'tree-sitter-bash']:
    r = run([here + '/target/release/ltk-parser-spike', '--accept', here + '/mutants.jsonl', c])
    lenient = [s for s, x, b in zip(srcs, r, bash) if x == 'true' and b == 'false']
    strict = [s for s, x, b in zip(srcs, r, bash) if x == 'false' and b == 'true']
    ex[c] = (lenient[:6], strict[:6])
    print(f"{c:<18}{sum(a==b for a,b in zip(r,go)):>9}{sum(a==b for a,b in zip(r,bash)):>9}{len(lenient):>14}{len(strict):>14}{r.count('panic'):>7}")
lenient = [s for s, x, b in zip(srcs, go, bash) if x == 'true' and b == 'false']
strict = [s for s, x, b in zip(srcs, go, bash) if x == 'false' and b == 'true']
print(f"{'mvdan (ref)':<18}{'':>9}{sum(a==b for a,b in zip(go,bash)):>9}{len(lenient):>14}{len(strict):>14}")
ex['mvdan'] = (lenient[:6], strict[:6])
for c, (l, s) in ex.items():
    print('--', c, 'lenient:', [x[:50] for x in l]); print('   ', c, 'strict:', [x[:50] for x in s])
