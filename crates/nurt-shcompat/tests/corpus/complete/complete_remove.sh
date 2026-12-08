complete -W a x y z
complete -r x
complete -p
complete -r nosuch
echo st=$?
complete -r
complete -p
echo st=$?
