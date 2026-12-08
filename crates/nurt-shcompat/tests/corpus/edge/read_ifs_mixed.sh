printf ' a , b ;c\n' | { IFS=' ,;' read a b c; echo "[$a][$b][$c]"; }
