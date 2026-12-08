ulimit -S -s | grep -c '^[0-9]*$\|unlimited'
ulimit -c
ulimit -H -c | grep -c .
