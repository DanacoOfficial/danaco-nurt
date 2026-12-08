v=$(cat <<EOF
in subst
EOF
)
echo "$v"
w=$(cat <<'EOF'
a $b
EOF
); echo "$w"
echo "$(cat <<EOF
x
EOF
) end"
