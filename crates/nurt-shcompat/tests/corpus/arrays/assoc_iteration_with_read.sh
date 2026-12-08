declare -A m=([a]=1 [b]=2)
while IFS= read -r k; do echo "$k->${m[$k]}"; done < <(printf '%s\n' "${!m[@]}" | sort)
