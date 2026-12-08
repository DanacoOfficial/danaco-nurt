printf 'a\tb\tc\n' | { IFS=$'\t' read -r x y z; echo "[$x][$y][$z]"; }
