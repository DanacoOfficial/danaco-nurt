printf '2\n1\n' | { select x in a b c; do echo "got $x ($REPLY)"; done; } 2>&1
printf '9\n' | { select x in a b; do echo "[$x] $REPLY"; break; done; } 2>&1
