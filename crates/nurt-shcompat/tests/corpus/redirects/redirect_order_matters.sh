f() { echo out; echo err >&2; }
f 2>&1 >/dev/null | cat
f >/dev/null 2>&1; echo "none above"
f 2>/dev/null >&2 | cat
