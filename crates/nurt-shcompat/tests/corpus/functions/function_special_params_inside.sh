f() { echo "$0|$#|$*|$@|${FUNCNAME[0]}|${FUNCNAME[1]-top}"; }
f a b
g() { f x; }
g
