n=0; total=0
while IFS= read -r line; do n=$((n+1)); total=$((total + ${#line})); done
echo "$n lines, $total chars"
