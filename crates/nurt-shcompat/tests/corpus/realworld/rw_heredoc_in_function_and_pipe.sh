f() { cat <<EOF
arg1=$1
EOF
}
f hello | tr a-z A-Z
cat <<A <<B
first
A
second
B
