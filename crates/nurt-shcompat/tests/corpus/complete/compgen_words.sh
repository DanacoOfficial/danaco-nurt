compgen -W 'b a c'
echo st=$?
compgen -W 'b a c' -- a
compgen -W 'b a c' -- ''
compgen -W 'b a c' -- z
echo st=$?
compgen -W ''
echo st=$?
compgen -W 'a a b'
