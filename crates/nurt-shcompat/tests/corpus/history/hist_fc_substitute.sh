echo hello world
fc -s
fc -s hello=bye
fc -s echo
echo st=$?
fc -s nosuch
echo st=$?
