f() { cat <<EOF
body $1
EOF
echo after; }
declare -f f
