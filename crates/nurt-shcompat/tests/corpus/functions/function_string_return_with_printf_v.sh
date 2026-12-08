f() { local -n out=$1; printf -v out '%s-%s' a b; }
f res
echo "$res"
