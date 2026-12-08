count=0
while read -r cmd arg; do
  case $cmd in
    add) count=$((count + arg));;
    sub) count=$((count - arg));;
    show) echo "count=$count";;
    quit) break;;
    *) echo "unknown: $cmd";;
  esac
done <<'EOF'
add 5
add 7
show
sub 2
bogus
show
quit
show
EOF
