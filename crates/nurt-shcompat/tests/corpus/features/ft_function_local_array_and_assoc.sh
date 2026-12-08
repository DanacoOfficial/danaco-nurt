f() { local -a a=(1 2); local -A m=([k]=v); echo "${a[@]} ${m[k]}"; }
f
echo "${a-unset} ${m-unset}"
g() { local x=1; local x; echo "[${x-unset}]"; }
g
h() { local x; echo "[${x-unset}]"; }
x=outer; h
