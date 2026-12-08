trap 'echo parent' USR1
( kill -USR1 $BASHPID )
echo "rc=$?"
