x=1
unset v
printf '[%s]\n' "${v:-$x-$((x+1))-$(echo cmd)}" "${v:-a b}" ${v:-a b}
