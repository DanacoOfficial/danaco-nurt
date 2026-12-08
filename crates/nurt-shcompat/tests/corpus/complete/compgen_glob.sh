touch ax ay bz
compgen -G 'a*'
echo --
compgen -G 'a*' -- b
echo --
compgen -G 'a*' -W 'ax zz' -- a
echo --
compgen -G 'nosuch*'
echo st=$?
