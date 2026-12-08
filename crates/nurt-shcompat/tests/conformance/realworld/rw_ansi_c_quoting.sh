echo $'a\tb\nc' | od -c | head -2
echo $'\x41\101é' | od -c | head -1
echo $'it\'s'
printf '%s\n' $'\e[1m' | od -c | head -1
