f() { false; }
g() { f; echo "g got $?"; return 2; }
g; echo "main got $?"
h() { return 0; }
h && echo and_ok
f || echo or_ok
