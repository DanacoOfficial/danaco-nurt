complete -W 'a b'
echo st=$?
complete -A user
echo st=$?
complete -W 'a b' --
echo st=$?
