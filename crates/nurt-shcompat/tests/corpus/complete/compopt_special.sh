complete -W a -D
compopt -o nospace -D
complete -p
compopt -o nospace -E
echo st=$?
compopt -o bogus -D
echo st=$?
compopt -z
echo st=$?
compopt -o
echo st=$?
