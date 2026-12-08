printf 'ab\ncd\n' | { read -N 5 x; echo "[$x]"; }
