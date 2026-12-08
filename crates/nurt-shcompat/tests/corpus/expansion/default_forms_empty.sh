v=
printf '[%s]\n' "${v:-d}" "${v-d}" "${v:+a}" "${v+a}"
echo "${v:=assigned}" "$v"
v=
echo "${v=kept}" "[$v]"
