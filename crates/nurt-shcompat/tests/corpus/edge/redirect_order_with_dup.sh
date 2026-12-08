f() { echo out; echo err >&2; }; f 2>&1 >/dev/null | wc -l | tr -d ' '; f >/dev/null 2>&1 | wc -l | tr -d ' '
