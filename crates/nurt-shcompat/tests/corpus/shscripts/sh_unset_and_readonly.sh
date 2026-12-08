x=1; unset x; echo "[${x-unset}]"
readonly r=5; echo $r
f() { :; }; unset -f f; type f >/dev/null 2>&1 || echo gone
export E=1; env | grep -c '^E=1$'
unset E; env | grep -c '^E=' 
