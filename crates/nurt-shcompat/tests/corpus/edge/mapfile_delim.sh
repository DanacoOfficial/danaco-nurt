printf 'a;b;c' | { mapfile -t -d ';' x; declare -p x; }
