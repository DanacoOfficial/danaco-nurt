export E1=a E2=b
env | grep -c '^E[12]='
export -n E1
env | grep -c '^E1='
declare -x | grep -c '^declare -x E2='
export -p | grep -c ' E2='
