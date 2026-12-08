printf '1\n2\n3\n4\n5\n' | { mapfile -t -s 1 -n 3 a; echo "${a[@]}"; }
printf 'a\nb\n' | { mapfile -t -c 1 -C 'echo cb' a; echo "${a[@]}"; }
printf 'x\n' | { mapfile -u 0 -t a; echo "${a[@]}"; }
