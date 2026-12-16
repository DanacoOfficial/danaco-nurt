ulimit -n | grep -c '^[0-9]*$'
ulimit -c | grep -cE '^([0-9]+|unlimited)$'
(ulimit -c 0; ulimit -c)
