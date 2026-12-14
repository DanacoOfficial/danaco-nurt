echo $'a\tb' $'new\nline' $'\x41\101é' $'\'quoted\'' $'back\\slash' $'\e[0m' | od -An -v -tx1 | tr -d " \n"; echo
echo $'a\0b' | od -An -v -tx1 | tr -d " \n"; echo
echo $'\cA' | od -An -v -tx1 | tr -d " \n"; echo
