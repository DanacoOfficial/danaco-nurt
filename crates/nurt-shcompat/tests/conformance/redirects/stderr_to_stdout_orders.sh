f() { echo out; echo err >&2; }
f 2>&1 | cat
f > /dev/null 2>&1; echo "[$?]"
f 2>&1 >/dev/null | cat
f >/dev/null 2>&1 | cat
