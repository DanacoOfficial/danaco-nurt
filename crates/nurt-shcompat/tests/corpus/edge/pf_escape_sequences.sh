printf 'a\tb\nc\\d\e[0m\a\b\f\v\r\n' | od -An -v -tx1 | tr -d " \n"; echo
