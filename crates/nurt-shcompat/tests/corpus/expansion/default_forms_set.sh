v=val
printf '[%s]\n' "${v:-d}" "${v-d}" "${v:+a}" "${v+a}"
echo "${v:=other}" "${v=other}" "$v"
