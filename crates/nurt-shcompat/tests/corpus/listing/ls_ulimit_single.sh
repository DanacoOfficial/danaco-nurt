ulimit -S -s | grep -c '^[0-9]*$\|unlimited'
ulimit -c | grep -c '^[0-9]*$\|^unlimited$'
ulimit -H -c | grep -c .
