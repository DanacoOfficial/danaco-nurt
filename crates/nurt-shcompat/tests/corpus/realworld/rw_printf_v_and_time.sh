printf -v out '%05d' 42; echo "$out"
printf -v arr[2] '%s' x; echo "${arr[2]}"
printf '%(%Y)T\n' 0
printf '%s %s\n' "$(printf '%(%H:%M)T' 0)" x
