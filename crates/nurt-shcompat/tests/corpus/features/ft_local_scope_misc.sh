x=1
f() { local x=2; g; echo "f:$x"; }
g() { echo "g:$x"; x=3; }
f; echo "global:$x"
h() { local y=1; unset y; echo "[${y-u}]"; }
y=outer; h; echo "$y"
