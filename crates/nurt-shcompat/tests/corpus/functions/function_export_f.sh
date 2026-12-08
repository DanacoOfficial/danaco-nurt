f() { echo exported f; }
export -f f
bash -c 'f' 2>&1
bash -c 'declare -F f' 2>&1
export -nf f
bash -c 'f' 2>&1 | head -1
