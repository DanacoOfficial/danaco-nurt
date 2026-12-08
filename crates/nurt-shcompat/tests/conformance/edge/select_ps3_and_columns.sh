PS3='pick: '; printf '2\n' | { select x in a b c; do echo "$x"; break; done; } 2>&1
