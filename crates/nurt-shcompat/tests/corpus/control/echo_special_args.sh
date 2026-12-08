echo -e '\x41\0101B\U00000043'
echo -e 'a\\b'
echo -e '\e[1m' | od -c | head -1
echo -en '\0'
echo | od -c | head -1
