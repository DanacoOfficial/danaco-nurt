declare -A m
echo "[${m[@]}]" "${#m[@]}"
for k in "${!m[@]}"; do echo never; done
echo done
