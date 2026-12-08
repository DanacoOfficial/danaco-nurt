f() { echo one; }
f
f() { echo two; }
f
unset -f f
f 2>&1 | head -1
echo "rc=$?"
g() { echo g; }
declare -f g
unset f g
