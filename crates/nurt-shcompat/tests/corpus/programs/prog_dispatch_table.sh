declare -A handlers=([add]=do_add [mul]=do_mul)
do_add() { echo $(( $1 + $2 )); }
do_mul() { echo $(( $1 * $2 )); }
for cmd in "add 2 3" "mul 4 5" "div 1 2"; do
  set -- $cmd; op=$1; shift
  if [[ -n ${handlers[$op]-} ]]; then "${handlers[$op]}" "$@"; else echo "unknown op: $op"; fi
done
