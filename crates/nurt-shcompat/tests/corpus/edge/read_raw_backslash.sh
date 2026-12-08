printf 'a\\tb\n' | { read -r x; echo "[$x]"; read y < <(printf 'a\\tb\n'); echo "[$y]"; }
