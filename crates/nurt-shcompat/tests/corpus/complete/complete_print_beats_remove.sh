complete -W a x y
complete -pr x
echo st=$?
complete -rp y
echo st=$?
complete -p
