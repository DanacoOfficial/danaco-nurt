echo a >&2 2>/dev/null
printf '%s\n' x 1>&2 2>/dev/null
echo b 2>&1 1>&2 | cat
