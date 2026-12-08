x=global
f() { local x=local; unset x; echo "[${x-unset}]"; g; }
g() { echo "g sees [${x-unset}]"; }
f
echo "$x"
