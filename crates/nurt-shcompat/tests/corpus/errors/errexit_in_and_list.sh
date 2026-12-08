set -e
false && echo no
echo "survives left side of and"
true && false
echo "not reached"
