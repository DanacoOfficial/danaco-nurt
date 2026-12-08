export E1=a E2
export -p | grep -E 'E1|E2'
export -n E1
export -p | grep -E 'E1|E2'
unset E1
export | grep -c '^declare -x E1'
