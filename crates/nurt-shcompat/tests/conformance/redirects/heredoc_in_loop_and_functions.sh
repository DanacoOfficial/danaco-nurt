for i in 1 2; do
  cat <<EOF
loop $i
EOF
done
f() {
  while read -r l; do echo "f:$l"; done <<EOF
a
b
EOF
}
f
