ulimit -S -s | grep -cE '^[0-9]*$|unlimited'
ulimit -c | grep -cE '^([0-9]+|unlimited)$'
ulimit -H -c | grep -c .
