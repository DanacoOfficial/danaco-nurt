declare -A m
m[1+1]=x
m[2]=y
m[02]=z
echo "${#m[@]}"
for k in "${!m[@]}"; do echo "[$k]=${m[$k]}"; done | sort
