[ "a" \< "b" ] && echo lt
[ "b" \> "a" ] && echo gt
[ "a b" = "a b" ] && echo spaces
[ 10 -lt 9 ] || echo numeric_not_string
[ "10" \< "9" ] && echo string_lt
v=
[ $v = "" ] 2>&1; echo "rc=$?"
[ "$v" = "" ] && echo quoted_ok
