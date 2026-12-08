printf 'a:b:c\n' | { IFS=: read -r x y z; echo "$x|$y|$z"; }
printf 'a::c\n' | { IFS=: read -r x y z; echo "$x|$y|$z"; }
printf ':a\n' | { IFS=: read -r x y; echo "[$x]|[$y]"; }
printf 'a b\n' | { IFS= read -r x; echo "[$x]"; }
printf '  a b  \n' | { IFS=' ' read -r x y; echo "[$x][$y]"; }
printf 'a, b\n' | { IFS=', ' read -r x y; echo "[$x][$y]"; }
