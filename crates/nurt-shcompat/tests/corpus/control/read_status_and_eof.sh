printf 'no newline' | { read -r x; echo "rc=$? [$x]"; }
printf '' | { read -r x; echo "rc=$? [$x]"; }
printf 'a\n' | { read -r x; echo "rc=$?"; read -r x; echo "rc=$?"; }
