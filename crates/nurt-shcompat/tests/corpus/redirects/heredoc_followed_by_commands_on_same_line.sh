cat <<EOF && echo after
body
EOF
if true; then cat <<EOF
in if
EOF
fi
