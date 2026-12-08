declare -A stock=([apple]=5 [pear]=0 [fig]=12)
for item in apple pear fig plum; do
  if [[ -v stock[$item] ]]; then (( stock[$item] > 0 )) && echo "$item: ${stock[$item]}" || echo "$item: out"; else echo "$item: unknown"; fi
done
total=0; for q in "${stock[@]}"; do total=$((total+q)); done; echo "total $total"
