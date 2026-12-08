rows=(row1 row2); row1=(1 2 3); row2=(4 5)
for r in "${rows[@]}"; do declare -n ref=$r; echo "$r: ${#ref[@]} items, sum=$(( ${ref[@]/%/+}0 ))"; done
