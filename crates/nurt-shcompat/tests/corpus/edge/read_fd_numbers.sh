exec 3<<EOF
l1
l2
EOF
read -u 3 a; read -u 3 b; echo "$a $b"
