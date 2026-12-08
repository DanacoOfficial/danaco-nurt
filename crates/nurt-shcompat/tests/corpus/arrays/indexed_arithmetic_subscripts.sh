a=(zero one two three)
i=1
echo "${a[i]}" "${a[i+1]}" "${a[$((i*2))]}" "${a[i++]}" "$i"
a[i+1]=new
echo "${a[@]}"
