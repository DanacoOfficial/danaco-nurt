ulimit -S -n | grep -c '^[0-9]*$'
ulimit -H -c > /dev/null; echo "rc=$?"
ulimit -a | sed 's/ [^ ]*$//'
ulimit -z 2>&1 | head -1
