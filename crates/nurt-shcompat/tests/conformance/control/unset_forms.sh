a=1 b=2
unset a b
echo "[${a-u}${b-u}]"
f() { :; }
unset -f f
declare -F f; echo "rc=$?"
arr=(1 2 3)
unset arr[1]
echo "${arr[@]}"
unset -v arr
echo "[${arr[@]-u}]"
