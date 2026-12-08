name=World; items=(a b c)
cat <<EOF
Hello, $name!
Items: ${items[*]}
Count: ${#items[@]}
Sum: $((1+2+3))
Date-free: $(echo computed)
Escaped: \$name and \\ and \`tick\`
EOF
