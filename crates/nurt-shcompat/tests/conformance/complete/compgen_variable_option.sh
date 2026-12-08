compgen -V arr -W 'a b c'
echo st=$? ${#arr[@]} ${arr[1]}
compgen -V arr -W 'x y' z
echo st=$? "${#arr[@]}"
declare -p arr
compgen -V 1x -W a
echo st=$?
readonly ro=1
compgen -V ro -W a
echo st=$?
compgen -V
echo st=$?
compgen -V arr2
echo st=$?
declare -p arr2
compgen -V arr3 -W a -P x -S y
declare -p arr3
compgen -V 'arr[1]' -W a
echo st=$?
declare -A m
compgen -V m -W a
echo st=$?
