printf 'x\n' | { read -p 'prompt> ' v; echo "[$v]"; } 2>&1
