epoch=86400
printf '%(%Y-%m-%d)T\n' "$epoch"
printf '%(%H:%M:%S)T\n' $((epoch + 3661))
printf '%(%A %B %d)T\n' 0
d=$(printf '%(%j)T' 1000000); echo "day of year: $d"
