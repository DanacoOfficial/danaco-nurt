printf 'a\\ b c\n' | { read x y; echo "$x|$y"; }
printf 'a\\ b c\n' | { read -r x y; echo "$x|$y"; }
printf 'line1\\\nline2\n' | { read x; echo "$x"; }
printf 'a,b;c\n' | { IFS=',;' read x y z; echo "$x $y $z"; }
printf 'abc' | { read -n 2 x; echo "$x"; }
printf 'abc\n' | { read -N 2 x; echo "$x"; }
printf 'a b\n' | { read -d ' ' x; echo "$x"; }
