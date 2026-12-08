set -eE
trap 'echo "failed at line $LINENO"' ERR
f() { false; }
f
echo not_reached
