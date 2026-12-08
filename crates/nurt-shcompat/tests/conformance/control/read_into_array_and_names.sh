printf 'a b c\n' | { read -a arr; echo "${#arr[@]} ${arr[1]}"; }
printf 'a b c\n' | { read -r 'arr2[1]' rest; echo "${arr2[1]} $rest"; }
printf 'x y\n' | { read -r v w; declare -p v w; }
