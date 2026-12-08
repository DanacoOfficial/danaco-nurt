declare -A m
while read -r k v; do m[$k]=$v; done <<'EOF'
alpha 1
beta 2
EOF
echo "${m[alpha]} ${m[beta]} ${#m[@]}"
