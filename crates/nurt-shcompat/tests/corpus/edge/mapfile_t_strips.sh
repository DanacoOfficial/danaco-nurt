printf 'a\nb\n' | { mapfile -t x; printf '[%s]' "${x[@]}"; echo; }
