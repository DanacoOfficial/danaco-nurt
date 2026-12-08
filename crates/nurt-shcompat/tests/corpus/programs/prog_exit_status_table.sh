for cmd in true false "exit 3" "kill -0 99999999" "test -d /" "[ 1 -eq 2 ]" "nonexistent_xyz"; do ( eval "$cmd" ) 2>/dev/null; echo "$cmd => $?"; done
