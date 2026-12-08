printf 'a b c\n' | { read x y z; echo "$x|$y|$z"; }
printf 'a b c d\n' | { read x y; echo "$x|$y"; }
printf 'one\n' | { read -r line; echo "$line"; }
printf 'a\\\nb\n' | { read line; echo "$line"; }
printf 'x:y\n' | { IFS=: read a b; echo "$a $b"; }
