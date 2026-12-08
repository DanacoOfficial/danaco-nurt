complete -W 1 x y z
complete -p z x
complete -p y nosuch x
echo st=$?
