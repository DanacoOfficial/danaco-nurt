printf 'a b c\n' | { read x y; echo "$x|$y"; }
printf 'one\ntwo\n' | while read l; do echo "[$l]"; done
printf 'a\\\nb\n' | { read l; echo "$l"; }
printf 'a\\\nb\n' | { read -r l; echo "$l"; }
echo "  trim  " | { read l; echo "[$l]"; }
