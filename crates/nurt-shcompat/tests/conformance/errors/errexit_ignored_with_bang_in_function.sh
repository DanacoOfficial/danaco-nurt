set -e
f() { ! true; echo "after bang in f"; }
f
echo "end"
