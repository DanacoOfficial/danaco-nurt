readonly a=1
a=2 2>&1; echo "rc=$?"
declare -r b=1; declare b=2 2>&1; echo "rc=$?"
unset a 2>&1; echo "rc=$?"
readonly -f 2>&1 | head -1
f() { :; }; readonly -f f; f() { :; } 2>&1; echo "rc=$?"
