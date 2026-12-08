printf '%d\n' abc 2>&1; echo "rc=$?"
printf '%z\n' 2>&1; echo "rc=$?"
printf 2>&1 | head -1; echo "rc=$?"
printf -- '-x\n'
printf '%d\n' 99999999999999999999 2>&1
printf '%d' 3.5 2>&1; echo
