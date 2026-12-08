f() { return 300; }
f; echo $?
g() { return -1; } 2>/dev/null
g; echo $?
h() { echo out; return 2; }
v=$(h); echo "v=$v rc=$?"
