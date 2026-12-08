declare -A memo
fib() { local n=$1; [[ -n ${memo[$n]} ]] && { echo "${memo[$n]}"; return; }; local r; if (( n < 2 )); then r=$n; else r=$(( $(fib $((n-1))) + $(fib $((n-2))) )); fi; memo[$n]=$r; echo "$r"; }
fib 20
