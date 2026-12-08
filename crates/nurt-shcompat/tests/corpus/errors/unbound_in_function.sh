set -u
f() { echo "in f: $1"; echo "after use"; }
f
echo "after f"
