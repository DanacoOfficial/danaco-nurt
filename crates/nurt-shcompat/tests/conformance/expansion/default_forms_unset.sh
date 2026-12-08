unset v
printf '[%s]\n' "${v:-d}" "${v-d}" "${v:+a}" "${v+a}"
echo "${v:=assigned}" "$v"
unset v
echo "${v=assigned}" "$v"
