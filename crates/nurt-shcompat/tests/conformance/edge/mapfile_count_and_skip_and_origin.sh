printf '1\n2\n3\n4\n' | { mapfile -t -n 2 -s 1 -O 5 x; declare -p x; }
