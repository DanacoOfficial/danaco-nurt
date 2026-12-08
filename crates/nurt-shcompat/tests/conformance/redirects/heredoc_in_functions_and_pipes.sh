f() { cat <<EOF
in function $1
EOF
}
f arg
cat <<EOF | tr a-z A-Z
piped heredoc
EOF
