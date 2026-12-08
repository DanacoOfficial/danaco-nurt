printf -v var '%s-%s' a b
echo "$var"
printf -v 'arr[1]' '%d' 7
echo "${arr[1]}"
printf '%(%Y)T\n' 0 | grep -c '^19'
printf '%(%s)T\n' 100
printf -v t '%(%H:%M)T' 3600
echo "$t" | grep -c '^[0-9][0-9]:[0-9][0-9]$'
