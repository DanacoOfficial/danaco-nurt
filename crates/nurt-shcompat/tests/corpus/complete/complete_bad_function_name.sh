complete -F 'f g' x
echo st=$?
complete -F 'a-b' x
echo st=$?
complete -F 'a.b' y
echo st=$?
complete -p
