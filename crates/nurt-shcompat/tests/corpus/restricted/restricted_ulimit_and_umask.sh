umask 022
echo status=$?
ulimit -c > /dev/null
echo status=$?
