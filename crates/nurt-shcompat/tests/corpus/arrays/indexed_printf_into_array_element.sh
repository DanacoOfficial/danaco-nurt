printf -v 'a[2]' '%s' hello
declare -p a
printf -v a[0] '%d' 42
declare -p a
