printf 'a\0b\0' | { read -d '' x; echo "[$x]"; read -d '' y; echo "[$y]"; }
