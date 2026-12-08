a=(1 2 3)
unset a[1]
declare -p a
unset 'a[@]'
declare -p a 2>&1
b=(1 2 3)
unset b
declare -p b 2>&1
