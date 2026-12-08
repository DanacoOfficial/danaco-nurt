unset v
printf '[%s]\n' "${v:-'single'}" "${v:-"double"}" ${v:-"a b"} "${v:-\$x}"
