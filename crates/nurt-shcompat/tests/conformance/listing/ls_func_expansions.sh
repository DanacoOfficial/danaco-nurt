f() { echo "$a" ${b:-d} ${#c} ${d[@]} "${e[*]}" $((1+2)) $(cmd) `old` ${f%x} ${g/a/b} ${h^^}; }
declare -f f
