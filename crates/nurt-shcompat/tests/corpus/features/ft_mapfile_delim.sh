printf 'a,b,c' | { mapfile -d, arr; printf '[%s]' "${arr[@]}"; echo; }
printf 'a\0b\0' | { mapfile -d '' arr; echo "${#arr[@]}"; }
printf '1\n2\n3\n' | { mapfile -t -O 2 arr; declare -p arr; }
