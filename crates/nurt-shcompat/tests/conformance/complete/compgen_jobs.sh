sleep 30 &
compgen -j
compgen -A running
echo st=$?
compgen -A stopped
echo st=$?
kill %1
wait
