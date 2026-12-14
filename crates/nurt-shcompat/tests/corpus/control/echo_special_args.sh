echo -e '\x41\0101B\U00000043'
echo -e 'a\\b'
echo -e '\e[1m' | od -An -v -tx1 | tr -d " \n"; echo
echo -en '\0'
echo | od -An -v -tx1 | tr -d " \n"; echo
