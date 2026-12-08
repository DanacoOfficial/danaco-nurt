set -e
trap 'echo "exit trap status $?"' EXIT
false
echo "not reached"
