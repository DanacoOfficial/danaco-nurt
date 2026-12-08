shopt -u patsub_replacement 2>/dev/null
v=abc
echo "${v/b/[&]}" 
shopt -s patsub_replacement 2>/dev/null
echo "${v/b/[&]}" "${v/b/[\&]}"
