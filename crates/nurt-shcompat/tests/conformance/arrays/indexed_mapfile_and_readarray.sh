printf 'a\nb\nc\n' | { mapfile -t arr; declare -p arr; }
printf 'a\nb\nc\n' | { mapfile arr; declare -p arr; }
printf 'a\nb\nc\nd\n' | { mapfile -t -n 2 arr; declare -p arr; }
printf 'a\nb\nc\nd\n' | { mapfile -t -s 1 -n 2 arr; declare -p arr; }
printf 'a\nb\n' | { mapfile -t -O 3 arr; declare -p arr; }
printf 'a,b,c' | { mapfile -d , -t arr; declare -p arr; }
printf 'x\ny\n' | { readarray -t r2; echo "${r2[@]}"; }
