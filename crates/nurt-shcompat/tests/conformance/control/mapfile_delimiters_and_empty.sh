printf 'a\0b\0' | { mapfile -d '' -t a; echo "${#a[@]} ${a[0]} ${a[1]}"; }
printf '' | { mapfile -t a; echo "${#a[@]}"; }
printf '\n\n' | { mapfile -t a; echo "${#a[@]}"; }
