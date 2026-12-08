declare -A m=([a]=1 [b]=2)
unset 'm[a]'
echo "${#m[@]}" "${m[a]-gone}"
[[ -v m[b] ]] && echo has_b
[[ -v m[a] ]] || echo no_a
unset m
declare -p m 2>&1
