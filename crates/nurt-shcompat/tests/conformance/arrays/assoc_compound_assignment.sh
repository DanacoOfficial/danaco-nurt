declare -A m=([a]=1 [b]=2 ["c d"]=3)
for k in "${!m[@]}"; do echo "$k=${m[$k]}"; done | sort
declare -A n
n=([x]=1 [y]=2)
echo "${#n[@]}"
