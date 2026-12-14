echo -e 'a\tb\\c\0101\x42C\e[m\ad' | od -An -v -tx1 | tr -d " \n"; echo
