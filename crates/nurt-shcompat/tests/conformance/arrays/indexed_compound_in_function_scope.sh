f() { arr=(1 2 3); }
f
echo "${arr[@]}"
g() { local arr=(a b); echo "${arr[@]}"; }
g
echo "${arr[@]}"
