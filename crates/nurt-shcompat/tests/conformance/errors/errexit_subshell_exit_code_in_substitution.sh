set -e
v=$( (echo out; exit 4) )
echo "not reached $v"
