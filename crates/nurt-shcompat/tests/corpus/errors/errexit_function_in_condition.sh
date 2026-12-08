set -e
f() { false; echo "in f continues"; }
if f; then echo "f ok"; fi
f || echo "f failed"
echo "after"
