set -u
trap 'echo "trap rc=$?"' EXIT
echo "$x"
echo "after"
