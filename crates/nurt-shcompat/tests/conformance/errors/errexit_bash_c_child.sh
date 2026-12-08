set -e
bash -c 'false; echo "child continues"' || echo "child failed"
bash -c 'set -e; false; echo "child not reached"'
echo "not reached"
