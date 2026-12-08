f() { echo "in f"; }
export -f f
type f
declare -f f > saved.txt
unset -f f
. saved.txt
f
