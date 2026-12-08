set -E
trap 'echo "err in $LINENO"' ERR
f() { false; echo "f continues"; }
f
echo "end"
