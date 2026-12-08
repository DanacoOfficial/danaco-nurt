declare -A m=([e]= [s]=x)
echo "[${m[e]-unset}]" "[${m[e]:-null}]" "[${m[missing]-unset}]" "[${m[s]:+set}]"
echo "${#m[@]}"
