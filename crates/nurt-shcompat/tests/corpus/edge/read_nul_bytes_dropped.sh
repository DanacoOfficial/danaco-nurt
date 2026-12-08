printf 'a\0b\n' | { read x; echo "[$x]"; } 2>&1
