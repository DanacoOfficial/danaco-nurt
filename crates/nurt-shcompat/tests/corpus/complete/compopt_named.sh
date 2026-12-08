complete -W a x
compopt -o nospace x
complete -p x
compopt -o filenames -o nosort x
complete -p x
compopt +o nospace x
complete -p x
compopt -o nospace nosuch
echo st=$?
