printf '%d\n' abc 2>&1; echo "rc=$?"
printf '%d\n' 12abc 2>&1; echo "rc=$?"
printf '%z\n' 2>&1; echo "rc=$?"
printf '%s\n' 2>&1; echo "rc=$?"
printf '%.2d\n' 5
printf '%*d|\n' 5 42
printf '%-*d|\n' 5 42
