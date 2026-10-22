# usage: python3 -I cmp.py 'case1' 'case2' ...  -- run each case through the Go oracle and both Rust candidates
import subprocess, sys, os
here = os.path.dirname(os.path.abspath(__file__))
for c in sys.argv[1:]:
    c = c.encode().decode('unicode_escape') if '\\n' in c else c
    print('###', repr(c))
    for cmd in ([here + '/target/oracle-one'], [here + '/target/release/ltk-parser-spike', '--one']):
        print(subprocess.run(cmd, input=c.encode(), capture_output=True).stdout.decode().rstrip())
