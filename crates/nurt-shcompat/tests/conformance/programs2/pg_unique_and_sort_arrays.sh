a=(b a c a b d)
declare -A seen; u=()
for e in "${a[@]}"; do [[ -z ${seen[$e]} ]] && { seen[$e]=1; u+=("$e"); }; done
echo "${u[@]}"
mapfile -t sorted < <(printf '%s\n' "${a[@]}" | sort -u)
echo "${sorted[@]}"
echo "${#sorted[@]}"
