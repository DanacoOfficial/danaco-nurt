printf 'a,b,,c\n' | { IFS=, read a b c d; echo "[$a][$b][$c][$d]"; }
