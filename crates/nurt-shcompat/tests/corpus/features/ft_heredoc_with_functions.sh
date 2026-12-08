f() { cat <<EOF
in f: $1
EOF
}
f arg
g() { cat; } <<EOF
redirected at def
EOF
g
