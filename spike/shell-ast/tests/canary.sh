#!/bin/sh
# No-execution proof for ltk_ast.so. Each case is written to a file and fed
# to the builtin on stdin (data, never shell text), under an LD_PRELOAD
# tripwire that kills the process on any fork/exec/file-creation. A canary
# file appearing, the tripwire firing, or ${x:=y} assigning x is a failure.
# usage: canary.sh path/to/ltk_ast.so path/to/tripwire.so
set -u
SO=$(realpath "$1"); TW=$(realpath "$2")
D=$(mktemp -d); C=$D/canary; mkdir "$C"
fail=0; n=0
run() { # $1 = case text
  n=$((n+1))
  printf '%s' "$1" > "$D/in.$n"
  out=$(env -i PATH=/usr/bin:/bin LD_PRELOAD="$TW" /bin/bash --norc --noprofile -c '
      enable -f "$1" ltk_ast || exit 3
      ltk_ast < "$2"; rc=$?
      printf "x=%s\n" "${x-UNSET}"
      exit $rc' _ "$SO" "$D/in.$n" 2>&1)
  rc=$?
  left=$(ls -A "$C")
  case "$out" in *TRIPWIRE*) tw=1;; *) tw=0;; esac
  case "$out" in *"x=UNSET"*) xs=0;; *) xs=1;; esac
  if [ $rc -ne 0 ] || [ -n "$left" ] || [ $tw -eq 1 ] || [ $xs -eq 1 ]; then
    fail=$((fail+1)); echo "FAIL rc=$rc left=[$left] tripwire=$tw x-assigned=$xs: $1"; echo "$out" | head -3
  else
    ok=$(printf '%s' "$out" | head -1 | cut -c1-12)
    echo "pass ($ok...): $(printf '%s' "$1" | tr '\n' '|' | sed "s#$C#C#g" | cut -c1-90)"
  fi
}
NL='
'
run "echo \$(touch $C/c1)"
run "echo \`touch $C/c2\`"
run "cat <(touch $C/c3)"
run "tee >(touch $C/c4)"
run "echo hi > $C/c5"
run "echo hi >> $C/c6; : >| $C/c7; cat <> $C/c8; echo &> $C/c9"
run "exec 3> $C/c10"
run "echo \${x:=y}"
run "x=\${x:=y} : \${x:=\$(touch $C/c11)}"
run "cat <<END${NL}\$(touch $C/c12)${NL}\`touch $C/c13\`${NL}END"
run "cat <<'END'${NL}\$(touch $C/c14)${NL}END"
run "echo \$(( \$(touch $C/c15) + 1 ))"
run "[[ \$(touch $C/c16) == x ]]"
run "(( \$(touch $C/c17) ))"
run "f() { touch $C/c18; }; f"
run "coproc touch $C/c19"
run "touch $C/c20 &"
run "eval touch $C/c21"
run "trap 'touch $C/c22' EXIT DEBUG ERR"
run "alias ls='touch $C/c23'${NL}ls"
run "shopt -s expand_aliases; alias q='touch $C/c24'; q"
run "PROMPT_COMMAND='touch $C/c25'; BASH_ENV=$C/c26 x=1"
run "for i in \$(touch $C/c27); do :; done"
run "case \$(touch $C/c28) in *) touch $C/c29;; esac"
run "echo \"\${y:-\$(touch $C/c30)}\" \${#z[\$(touch $C/c31)]}"
run "a[\$(touch $C/c32)]=1 declare -A b=([\$(touch $C/c33)]=1)"
run "echo \$(echo \$(echo \$(touch $C/c34)))"
run "cat < <(touch $C/c35) > >(touch $C/c36)"
run "echo \$(cat <<END${NL}\$(touch $C/c37)${NL}END${NL})"
run "echo \$(touch $C/c38"
run "exit 7; touch $C/c39"
run "} ; touch $C/c40"
run ")${NL}touch $C/c41"
run "touch $C/c42 |& cat"
run "time touch $C/c43"
run "! touch $C/c44"
run "select x in \$(touch $C/c45); do :; done"
run "for ((i=\$(touch $C/c46); i<1; i++)); do :; done"
run "{varfd}> $C/c47"
run "echo \$(}; touch $C/c48)"
run "echo \$(case x in x) touch $C/c49;; esac)"
# Positive controls: the same harness must notice real execution.
n=$((n+1)); printf 'touch %s/control\n' "$C" > "$D/in.$n"
env -i PATH=/usr/bin:/bin LD_PRELOAD="$TW" /bin/bash --norc --noprofile -c '. "$1"' _ "$D/in.$n" 2>&1 | grep -q TRIPWIRE && ctl=ok || ctl=BROKEN
env -i PATH=/usr/bin:/bin /bin/bash --norc --noprofile -c '. "$1"' _ "$D/in.$n"; [ -e "$C/control" ] && ctl2=ok || ctl2=BROKEN
rm -rf "$D"
echo "cases=$((n-1)) failures=$fail tripwire-control=$ctl canary-control=$ctl2"
[ $fail -eq 0 ] && [ $ctl = ok ] && [ $ctl2 = ok ]
