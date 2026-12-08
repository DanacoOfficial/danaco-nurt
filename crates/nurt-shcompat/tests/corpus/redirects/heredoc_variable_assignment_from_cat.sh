v=$(cat <<EOF
line1
line2
EOF
)
echo "[$v]"
read -r -d '' w <<EOF
text
EOF
echo "[$w]"
