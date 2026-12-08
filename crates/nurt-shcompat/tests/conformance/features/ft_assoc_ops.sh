declare -A m
m[a]=1; m[b]=2; m+=([c]=3 [d]=4)
for k in "${!m[@]}"; do echo "$k=${m[$k]}"; done | sort
unset 'm[a]'; echo "${#m[@]}"
m[x y]=sp; echo "${m[x y]}"
declare -A n=([one]=1); declare -p n
m=(); echo "${#m[@]}"
