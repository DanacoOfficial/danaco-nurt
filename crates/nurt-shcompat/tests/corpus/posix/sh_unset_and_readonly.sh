x=1
unset x
echo "[${x-unset}]"
readonly r=1
echo $r
( r=2 ) 2>/dev/null; echo "rc=$?"
f() { :; }
unset -f f
