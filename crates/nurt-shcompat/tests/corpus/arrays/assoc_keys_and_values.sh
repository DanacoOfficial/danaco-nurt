declare -A m=([k1]=v1 [k2]=v2)
printf '%s\n' "${!m[@]}" | sort
printf '%s\n' "${m[@]}" | sort
echo "${#m[@]}"
