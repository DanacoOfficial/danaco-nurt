printf '\n' | { read x; echo "rc=$? [$x]"; }
printf '' | { read x; echo "rc=$? [$x]"; }
printf 'last' | { read x; echo "rc=$? [$x]"; }
