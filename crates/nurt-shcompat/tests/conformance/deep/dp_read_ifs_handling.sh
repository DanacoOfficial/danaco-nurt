printf 'a  b   c\n' | { IFS=' ' read -r x y z; echo "$x|$y|$z"; }
printf ':a::b:\n' | { IFS=: read -r x y z w; echo "$x|$y|$z|$w"; }
printf 'a b c d\n' | { read -r x y; echo "$x|$y"; }
printf '  lead\n' | { read -r x; echo "[$x]"; }
printf '  lead\n' | { IFS= read -r x; echo "[$x]"; }
printf 'a\tb\n' | { IFS=$'\t' read -r x y; echo "$x|$y"; }
printf 'a:b\n' | { IFS=: read -ra arr; echo "${#arr[@]} ${arr[1]}"; }
printf 'x\n' | { read; echo "[$REPLY]"; }
