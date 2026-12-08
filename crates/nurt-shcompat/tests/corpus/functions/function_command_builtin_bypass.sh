f() { echo function; }
command f 2>&1 | head -1
f
type -t f
