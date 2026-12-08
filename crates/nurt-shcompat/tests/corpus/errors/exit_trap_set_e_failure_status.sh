set -e
trap 'echo "trap status=$?"' EXIT
(exit 12)
echo "not reached"
