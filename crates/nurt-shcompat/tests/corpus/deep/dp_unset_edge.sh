a=(1 2 3); unset a[1]; echo "${!a[@]}"
unset a; echo "[${a-unset}]"
declare -A m=([x]=1); unset m; echo "[${m-unset}]"
f() { :; }; unset f; type f >/dev/null 2>&1 && echo still
v=1; f2() { unset v; echo "[${v-unset}]"; }; f2; echo "[${v-unset}]"
g() { local v=2; unset v; echo "[${v-unset}]"; }; v=3; g; echo "$v"
