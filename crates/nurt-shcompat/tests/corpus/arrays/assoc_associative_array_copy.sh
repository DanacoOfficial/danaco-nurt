declare -A a=([x]=1 [y]=2)
declare -A b
for k in "${!a[@]}"; do b[$k]=${a[$k]}; done
echo "${#b[@]} ${b[x]} ${b[y]}"
