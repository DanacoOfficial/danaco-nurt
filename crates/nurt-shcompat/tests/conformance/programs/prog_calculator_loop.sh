while read -r a op b; do
  case $op in
    +) echo $((a + b));;
    -) echo $((a - b));;
    '*') echo $((a * b));;
    /) (( b )) && echo $((a / b)) || echo "division by zero";;
    %) echo $((a % b));;
    *) echo "bad op: $op";;
  esac
done <<'EOF'
6 + 3
10 - 4
7 * 6
8 / 0
9 / 2
17 % 5
1 ^ 1
EOF
