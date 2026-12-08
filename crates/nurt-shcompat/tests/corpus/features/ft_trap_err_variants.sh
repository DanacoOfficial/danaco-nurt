trap 'echo ERR $?' ERR
false
x=$(false)
(false)
f() { false; }
f
echo done
