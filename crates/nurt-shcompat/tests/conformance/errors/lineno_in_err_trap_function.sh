f() {
  false
}
trap 'echo "err at $LINENO"' ERR
f
echo done
