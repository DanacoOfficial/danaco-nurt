echo $'a\tb\nc' | od -An -v -tx1 | tr -d " \n"; echo
echo $'\x41\101é' | od -An -v -tx1 | tr -d " \n"; echo
echo $'it\'s'
printf '%s\n' $'\e[1m' | od -An -v -tx1 | tr -d " \n"; echo
