f() { echo out; echo err >&2; } > f.out 2> f.err
f
cat f.out f.err
