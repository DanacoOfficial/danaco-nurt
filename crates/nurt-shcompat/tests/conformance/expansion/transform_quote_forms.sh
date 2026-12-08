v="it's a \"test\""
echo "${v@Q}"
w=$'tab\there'
echo "${w@Q}" "${w@E}"
x='a b'
echo "${x@Q}"
