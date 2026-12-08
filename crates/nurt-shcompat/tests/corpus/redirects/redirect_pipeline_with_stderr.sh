f() { echo out; echo err >&2; }
f 2>&1 | wc -l | tr -d ' '
f |& wc -l | tr -d ' '
f 2>/dev/null | wc -l | tr -d ' '
