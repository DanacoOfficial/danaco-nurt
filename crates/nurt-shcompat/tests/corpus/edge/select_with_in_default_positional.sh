set -- a b; printf '1\n' | { select x; do echo "$x"; break; done; } 2>/dev/null
