printf 'a\\\nb\nc\n' | { read x; echo "[$x]"; read y; echo "[$y]"; }
