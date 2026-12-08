f() {
  cat <<EOF
function heredoc $1
EOF
}
f arg
