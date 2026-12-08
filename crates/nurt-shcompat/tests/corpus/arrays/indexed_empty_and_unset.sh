a=()
echo "${#a[@]}" "[${a[@]}]" "[${a[0]}]"
declare -p a
a[2]=x
echo "${#a[@]}"
unset 'a[2]'
echo "${#a[@]}"
declare -p a
unset a
declare -p a 2>&1
