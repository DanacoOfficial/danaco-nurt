printf '%s\n' a b c > l1; printf '%s\n' a x c > l2
diff <(sort l1) <(sort l2) | head -5
comm -12 <(sort l1) <(sort l2) | tr '\n' ' '; echo
while read -r a b; do echo "$a=$b"; done < <(paste -d' ' l1 l2)
