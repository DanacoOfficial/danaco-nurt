declare -A m=([foo]=bar)
k=foo
echo "${m[$k]}" "${m[${k}]}" "${m["$k"]}" "${m[foo]}"
