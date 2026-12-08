printf 'a b c\n' | { read -r x y z; echo "$x|$y|$z"; }
printf 'a b c d\n' | { read -r x y; echo "$x|$y"; }
printf 'a\n' | { read -r x y; echo "$x|$y|"; }
printf '  lead trail  \n' | { read -r x; echo "[$x]"; }
printf 'line\n' | { read; echo "[$REPLY]"; }
printf 'a\\\nb\n' | { read x; echo "[$x]"; }
printf 'a\\\nb\n' | { read -r x; echo "[$x]"; }
