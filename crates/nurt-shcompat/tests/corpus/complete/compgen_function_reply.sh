f() { COMPREPLY=(one two "three four"); }
compgen -F f
echo st=$?
f2() { echo "args: $# [$1] [$2] [$3]" >&2; COMPREPLY=(x); }
compgen -F f2 word
