printf 'a\nb\n' | { mapfile x; printf '[%s]' "${x[@]}" | od -An -v -tx1 | tr -d " \n"; echo; }
