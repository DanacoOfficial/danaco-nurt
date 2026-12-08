s='héllo'
echo "${#s}"
echo "${s:1:2}" | od -c | head -1
printf '%s' "$s" | wc -c
echo "${s^^}"
