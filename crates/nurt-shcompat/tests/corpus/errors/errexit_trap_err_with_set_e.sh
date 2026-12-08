set -e
trap 'echo "err trap $?"' ERR
echo before
false
echo "not reached"
