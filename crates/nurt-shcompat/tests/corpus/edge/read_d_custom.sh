printf 'one:two:three' | { read -d : a; read -d : b; read -d : c; echo "[$a][$b][$c] rc=$?"; }
