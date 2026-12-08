printf 'a b c\n' | { read -a arr; echo "${#arr[@]}:${arr[2]}"; }
printf 'x y\n' | { read -a arr extra; echo "${arr[@]}"; } 2>&1
