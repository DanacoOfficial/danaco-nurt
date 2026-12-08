declare -A m=(["a b"]=1 ["c]d"]=2)
unset 'm[a b]'
echo "${#m[@]}"
