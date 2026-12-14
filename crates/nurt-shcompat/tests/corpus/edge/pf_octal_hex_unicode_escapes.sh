printf '\101\x41A\U00000041\n'; printf '\0101\n' | od -An -v -tx1 | tr -d " \n"; echo
