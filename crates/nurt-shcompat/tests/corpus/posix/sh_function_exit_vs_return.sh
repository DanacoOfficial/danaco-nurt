f() { exit 9; }
( f ); echo "rc=$?"
g() { return 9; }
g; echo "rc=$?"
