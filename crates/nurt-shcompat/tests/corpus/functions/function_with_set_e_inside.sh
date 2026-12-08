f() { set -e; false; echo not_reached; }
f; echo "rc=$?"
echo "after f"
