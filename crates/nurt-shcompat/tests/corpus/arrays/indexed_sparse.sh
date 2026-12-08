a[3]=x a[7]=y
echo "${!a[@]}" "${#a[@]}"
for i in "${!a[@]}"; do echo "$i=${a[$i]}"; done
a[1]=z
echo "${a[@]}"
