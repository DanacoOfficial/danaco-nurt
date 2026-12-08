f() { trap 'echo returning' RETURN; echo body; }
f
echo after
g() { trap 'echo ret g' RETURN; h; }
h() { echo in h; }
g
