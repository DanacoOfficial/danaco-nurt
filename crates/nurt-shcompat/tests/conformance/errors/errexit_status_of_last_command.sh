set -e
false || true
echo "rc=$?"
true && echo "rc=$?"
