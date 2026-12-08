exec 3<<EOF
fd line
EOF
read -u 3 x
echo "[$x]"
read x <<< "herestring"
echo "$x"
read -r a b <<< "1 2 3"
echo "$a|$b"
