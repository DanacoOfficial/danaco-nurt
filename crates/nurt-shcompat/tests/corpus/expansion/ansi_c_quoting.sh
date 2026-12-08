echo $'a\tb' $'new\nline' $'\x41\101é' $'\'quoted\'' $'back\\slash' $'\e[0m' | od -c | head -3
echo $'a\0b' | od -c | head -2
echo $'\cA' | od -c | head -2
