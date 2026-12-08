compgen -A foo
echo st=$?
compgen -Z
echo st=$?
compgen -p
echo st=$?
compgen -o bogus
echo st=$?
compgen -W
echo st=$?
