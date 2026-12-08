declare -n r1=v; v=val; echo "$r1"; r1=new; echo "$v"
f() { local -n r=$1; r+=x; }
t=a; f t; echo "$t"
declare -n r2=arr[1]; arr=(1 2 3); echo "$r2"; r2=9; echo "${arr[@]}"
unset -n r1; echo "[${r1-unset}] $v"
declare -n loop=loop 2>&1; echo "rc=$?"
declare -p r2 2>&1 | head -1
