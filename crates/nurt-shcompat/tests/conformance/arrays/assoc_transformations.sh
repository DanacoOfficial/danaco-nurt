declare -A m=([a]=x [b]=y)
echo "${m[a]^^}" "${m[@]@U}" | tr ' ' '\n' | sort | tr '\n' ' '; echo
echo "${m[a]/x/z}" "${#m[a]}"
