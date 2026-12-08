compgen -s -- ssh | head -3
compgen -A service -- nosuchsvc
echo st=$?
