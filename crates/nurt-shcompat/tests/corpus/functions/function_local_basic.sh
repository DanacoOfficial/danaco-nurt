x=global
f() { local x=local; echo "in: $x"; }
f
echo "out: $x"
g() { local y; echo "[${y-unset}]"; y=set; echo "$y"; }
g
echo "[${y-unset}]"
