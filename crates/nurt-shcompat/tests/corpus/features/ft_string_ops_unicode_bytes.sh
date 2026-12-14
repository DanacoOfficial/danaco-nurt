s='héllo'
echo "${#s}"
echo "${s:1:2}" | od -An -v -tx1 | tr -d " \n"; echo
printf '%s' "$s" | wc -c | tr -d ' '
echo "${s^^}"
