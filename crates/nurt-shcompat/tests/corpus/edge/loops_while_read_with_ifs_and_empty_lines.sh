printf 'a b\n\nc d\n' | while IFS=' ' read -r x y; do echo "[$x][$y]"; done
