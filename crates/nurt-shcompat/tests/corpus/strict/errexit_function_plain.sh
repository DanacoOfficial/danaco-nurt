set -e
f() { false; echo in_f; }
f
echo not_reached
