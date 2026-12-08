name=World; items=(apple banana cherry); n=${#items[@]}
cat <<EOF
Hello, ${name}!
You have $n items:
$(for i in "${!items[@]}"; do printf '  %d. %s\n' $((i+1)) "${items[$i]}"; done)
Total: $(( n * 2 )) credits
EOF
