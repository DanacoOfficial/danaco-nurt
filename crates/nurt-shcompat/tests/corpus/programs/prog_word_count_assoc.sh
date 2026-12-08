declare -A count
while read -r line; do
  for w in $line; do w=${w,,}; w=${w//[^a-z]/}; [ -n "$w" ] && ((count[$w]++)); done
done <<'EOF'
The quick brown fox. The lazy dog!
the Fox and the dog; quick, quick.
EOF
for w in $(printf '%s\n' "${!count[@]}" | sort); do printf '%-6s %d\n' "$w" "${count[$w]}"; done
