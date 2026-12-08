declare -A m
k='a b'
m[$k]=1
m["x*y"]=2
m['$z']=3
m[]=4 2>&1
for key in "${!m[@]}"; do printf '[%s]=%s\n' "$key" "${m[$key]}"; done | sort
echo "${m[a b]}" "${m[x*y]}"
