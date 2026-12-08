printf 'a\nb\n' | { mapfile x; printf '[%s]' "${x[@]}" | od -c | head -2; }
