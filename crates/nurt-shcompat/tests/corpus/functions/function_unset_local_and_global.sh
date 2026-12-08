x=g
f() { local x=l; unset x; echo "1:[${x-u}]"; x=again; echo "2:$x"; }
f
echo "3:$x"
